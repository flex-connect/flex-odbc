#![allow(non_snake_case)]
// ABI test binaries are test-only; clippy's test allowances do not cover
// helper functions outside `#[test]`, and the DLL calls are raw C ABI.
#![allow(clippy::expect_used, clippy::panic, clippy::undocumented_unsafe_blocks)]
#![allow(clippy::too_many_lines)]

mod common;

use common::*;

#[test]
fn bind_parameter_through_the_dll() {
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
    let prepare: Symbol<'_, PrepareFn> =
        unsafe { library.get(b"SQLPrepare\0") }.expect("SQLPrepare");
    let bind_parameter: Symbol<'_, BindParameterFn> =
        unsafe { library.get(b"SQLBindParameter\0") }.expect("SQLBindParameter");
    let num_params: Symbol<'_, NumParamsFn> =
        unsafe { library.get(b"SQLNumParams\0") }.expect("SQLNumParams");
    let describe_param: Symbol<'_, DescribeParamFn> =
        unsafe { library.get(b"SQLDescribeParam\0") }.expect("SQLDescribeParam");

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

        // Before a successful prepare both parameter functions are HY010.
        let mut count: i16 = -1;
        assert_eq!(num_params(stmt, &mut count), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );

        let mut text = b"select * from customers where name = ? and id = ?\0".to_vec();
        assert_eq!(prepare(stmt, text.as_mut_ptr(), -3), SQL_SUCCESS);

        // SQLNumParams counts the `?` markers in the prepared text; bindings do
        // not change the count.
        assert_eq!(num_params(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 2);

        // A text input parameter binds.
        let mut value = b"customers\0".to_vec();
        let mut indicator: isize = 9;
        assert_eq!(
            bind_parameter(
                stmt,
                1,
                1,
                1,
                12,
                value.len(),
                0,
                value.as_mut_ptr().cast(),
                value.len() as isize,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!(num_params(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 2);

        // SQLDescribeParam forwards the question to the mock sidecar, which
        // reports a VARCHAR whose ColumnSize is 10 * ParameterNumber.
        let mut data_type: i16 = 0;
        let mut parameter_size: usize = 0;
        let mut decimal_digits: i16 = 0;
        let mut nullable: i16 = -1;
        assert_eq!(
            describe_param(
                stmt,
                1,
                &mut data_type,
                &mut parameter_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_SUCCESS
        );
        assert_eq!(data_type, 12);
        assert_eq!(parameter_size, 10);
        assert_eq!(decimal_digits, 0);
        assert_eq!(nullable, 1);

        assert_eq!(
            describe_param(
                stmt,
                2,
                &mut data_type,
                &mut parameter_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_SUCCESS
        );
        assert_eq!(parameter_size, 20);

        // A parameter past the markers is the sidecar's 07009.
        assert_eq!(
            describe_param(
                stmt,
                3,
                &mut data_type,
                &mut parameter_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"07009"
        );

        // Parameter 0 is an invalid descriptor index.
        assert_eq!(
            describe_param(
                stmt,
                0,
                &mut data_type,
                &mut parameter_size,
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
fn describe_param_repeats_identical_metadata_and_reprepare_reasks_through_the_dll() {
    let dir = tempfile::tempdir().expect("tempdir");
    let report = dir.path().join("report.txt");
    let report_text = report.display().to_string();
    with_mock_env(
        "ok",
        &[("MOCK_SIDECAR_REPORT", report_text.as_str())],
        |library| {
            // SAFETY: symbols resolved with the signatures the driver exports.
            let alloc: Symbol<'_, AllocHandleFn> =
                unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
            let free: Symbol<'_, FreeHandleFn> =
                unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
            let driver_connect: Symbol<'_, DriverConnectFn> =
                unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
            let prepare: Symbol<'_, PrepareFn> =
                unsafe { library.get(b"SQLPrepare\0") }.expect("SQLPrepare");
            let describe_param: Symbol<'_, DescribeParamFn> =
                unsafe { library.get(b"SQLDescribeParam\0") }.expect("SQLDescribeParam");
            let get_diag_rec: Symbol<'_, GetDiagRecFn> =
                unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");

            let describe_param_requests = || {
                std::fs::read_to_string(&report)
                    .unwrap_or_default()
                    .lines()
                    .filter(|line| *line == "request describe_param")
                    .count()
            };

            let mut env: SqlHandle = std::ptr::null_mut();
            let mut dbc: SqlHandle = std::ptr::null_mut();
            let mut stmt: SqlHandle = std::ptr::null_mut();

            // SAFETY: the driver owns whatever it allocates and we free it below.
            unsafe {
                assert_eq!(
                    alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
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

                let mut text = b"select * from customers where name = ? and id = ?\0".to_vec();
                assert_eq!(prepare(stmt, text.as_mut_ptr(), -3), SQL_SUCCESS);

                let call_describe = |number: u16| {
                    let mut data_type: i16 = -1;
                    let mut parameter_size: usize = 0;
                    let mut decimal_digits: i16 = -1;
                    let mut nullable: i16 = -1;
                    let return_code = describe_param(
                        stmt,
                        number,
                        &mut data_type,
                        &mut parameter_size,
                        &mut decimal_digits,
                        &mut nullable,
                    );
                    (
                        return_code,
                        data_type,
                        parameter_size,
                        decimal_digits,
                        nullable,
                    )
                };

                for _ in 0..2 {
                    assert_eq!(call_describe(1), (SQL_SUCCESS, 12, 10, 0, 1));
                }
                for _ in 0..2 {
                    assert_eq!(call_describe(2), (SQL_SUCCESS, 12, 20, 0, 1));
                }
                assert_eq!(describe_param_requests(), 2);

                // A re-prepare invalidates the cache even for identical text.
                let mut text = b"select * from customers where name = ? and id = ?\0".to_vec();
                assert_eq!(prepare(stmt, text.as_mut_ptr(), -3), SQL_SUCCESS);
                assert_eq!(call_describe(1), (SQL_SUCCESS, 12, 10, 0, 1));
                assert_eq!(describe_param_requests(), 3);

                // A failure past the markers is not cached.
                for expected in [4usize, 5] {
                    assert_eq!(call_describe(3).0, SQL_ERROR);
                    assert_eq!(
                        diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
                        *b"07009"
                    );
                    assert_eq!(describe_param_requests(), expected);
                }

                assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
                assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
                assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
            }
        },
    );
}

#[test]
fn descriptor_handles_follow_the_captured_states() {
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

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut desc: SqlHandle = std::ptr::null_mut();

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

        // A connection that is allocated but not open cannot allocate a
        // descriptor; the diagnostic belongs on the DBC.
        assert_eq!(alloc(SQL_HANDLE_DESC, dbc, &mut desc), SQL_ERROR);
        assert!(desc.is_null());
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"08003"
        );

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

        assert_eq!(alloc(SQL_HANDLE_DESC, dbc, &mut desc), SQL_SUCCESS);
        assert!(!desc.is_null());

        // A live descriptor is a subsidiary handle: the connection cannot be
        // freed until it is released.
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"HY010"
        );

        // A descriptor handle type cannot name a connection handle.
        assert_eq!(free(SQL_HANDLE_DESC, dbc), SQL_INVALID_HANDLE);

        assert_eq!(free(SQL_HANDLE_DESC, desc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DESC, desc), SQL_INVALID_HANDLE);

        // SQLDisconnect drops descriptors with statements; the stale token is
        // invalid afterwards.
        assert_eq!(alloc(SQL_HANDLE_DESC, dbc, &mut desc), SQL_SUCCESS);
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DESC, desc), SQL_INVALID_HANDLE);

        // Allocation after disconnect is 08003, on the still-allocated DBC.
        assert_eq!(alloc(SQL_HANDLE_DESC, dbc, &mut desc), SQL_ERROR);
        assert!(desc.is_null());
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"08003"
        );

        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

/// Column binding through the real DLL: a bound fetch writes the application
/// buffer and indicator, and bind failures leave the earlier binding alone.
#[test]
fn bind_col_through_the_dll() {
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
    let fetch: Symbol<'_, FetchFn> = unsafe { library.get(b"SQLFetch\0") }.expect("SQLFetch");
    let bind_col: Symbol<'_, BindColFn> =
        unsafe { library.get(b"SQLBindCol\0") }.expect("SQLBindCol");
    let free_stmt: Symbol<'_, FreeStmtFn> =
        unsafe { library.get(b"SQLFreeStmt\0") }.expect("SQLFreeStmt");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut data = [0xAAu8; 64];
    let mut indicator: isize = 77;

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

        let mut text = b"select name from customers order by customer_id\0".to_vec();
        assert_eq!(exec_direct(stmt, text.as_mut_ptr(), -3), SQL_SUCCESS);

        // Bind column 1 as ANSI text; the fetch writes "Alice" and its byte
        // length.
        assert_eq!(
            bind_col(
                stmt,
                1,
                SQL_C_CHAR,
                data.as_mut_ptr().cast(),
                data.len() as isize,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(indicator, 5);
        assert_eq!(&data[..6], b"Alice\0");

        // A bind past the one-column result is 07009 and leaves the binding
        // alone; an unknown C target is HY003.
        assert_eq!(
            bind_col(
                stmt,
                2,
                SQL_C_CHAR,
                data.as_mut_ptr().cast(),
                data.len() as isize,
                &mut indicator,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"07009"
        );
        assert_eq!(
            bind_col(
                stmt,
                1,
                9999,
                data.as_mut_ptr().cast(),
                data.len() as isize,
                &mut indicator,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY003"
        );

        // A null target with a non-null indicator is an indicator-only
        // binding: the next fetch writes the converted length (3 for "Bob")
        // and leaves the data buffer untouched.
        assert_eq!(
            bind_col(
                stmt,
                1,
                SQL_C_CHAR,
                std::ptr::null_mut(),
                data.len() as isize,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        data = [0xAAu8; 64];
        indicator = 77;
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(indicator, 3);
        assert_eq!(data, [0xAAu8; 64]);

        // A null target with a null indicator is a full unbind: the next fetch
        // writes nothing.
        assert_eq!(
            bind_col(
                stmt,
                1,
                SQL_C_CHAR,
                std::ptr::null_mut(),
                data.len() as isize,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        indicator = 77;
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(indicator, 77);
        assert_eq!(data, [0xAAu8; 64]);

        // SQLFreeStmt(SQL_UNBIND) succeeds with nothing bound.
        assert_eq!(free_stmt(stmt, SQL_UNBIND), SQL_SUCCESS);

        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

/// Descriptor field access through the real DLL: the implicit descriptor
/// handles, header and record reads, the read-only rule, and the error paths.
#[test]
fn get_desc_field_through_the_dll() {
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
    let bind_col: Symbol<'_, BindColFn> =
        unsafe { library.get(b"SQLBindCol\0") }.expect("SQLBindCol");
    let bind_parameter: Symbol<'_, BindParameterFn> =
        unsafe { library.get(b"SQLBindParameter\0") }.expect("SQLBindParameter");
    let get_stmt_attr: Symbol<'_, GetAttrFn> =
        unsafe { library.get(b"SQLGetStmtAttr\0") }.expect("SQLGetStmtAttr");
    let set_stmt_attr: Symbol<'_, SetAttrFn> =
        unsafe { library.get(b"SQLSetStmtAttr\0") }.expect("SQLSetStmtAttr");
    let get_desc_field: Symbol<'_, GetDescFieldFn> =
        unsafe { library.get(b"SQLGetDescField\0") }.expect("SQLGetDescField");
    let set_desc_field: Symbol<'_, SetDescFieldFn> =
        unsafe { library.get(b"SQLSetDescField\0") }.expect("SQLSetDescField");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();

    // SAFETY: the driver owns whatever it allocates; every handle is freed
    // below (the statement before the connection).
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

        // The four implicit descriptor attributes return stable non-null
        // tokens at SQLULEN width.
        let mut ard: SqlHandle = std::ptr::null_mut();
        let mut apd: SqlHandle = std::ptr::null_mut();
        let mut ird: SqlHandle = std::ptr::null_mut();
        let mut ipd: SqlHandle = std::ptr::null_mut();
        for (attribute, slot) in [
            (SQL_ATTR_APP_ROW_DESC, &mut ard as *mut SqlHandle),
            (SQL_ATTR_APP_PARAM_DESC, &mut apd as *mut SqlHandle),
            (SQL_ATTR_IMP_ROW_DESC, &mut ird as *mut SqlHandle),
            (SQL_ATTR_IMP_PARAM_DESC, &mut ipd as *mut SqlHandle),
        ] {
            assert_eq!(
                get_stmt_attr(stmt, attribute, slot.cast(), 0, std::ptr::null_mut()),
                SQL_SUCCESS
            );
            assert!(!(*slot).is_null(), "attribute {attribute} handle");
        }

        let mut small: i16 = -1;
        assert_eq!(
            get_desc_field(
                ard,
                0,
                SQL_DESC_ALLOC_TYPE,
                (&mut small as *mut i16).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(small, SQL_DESC_ALLOC_AUTO as i16);

        // ARD header defaults.
        let mut count: i16 = -1;
        assert_eq!(
            get_desc_field(
                ard,
                0,
                SQL_DESC_COUNT,
                (&mut count as *mut i16).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(count, 0);
        let mut array_size: usize = 0;
        assert_eq!(
            get_desc_field(
                ard,
                0,
                SQL_DESC_ARRAY_SIZE,
                (&mut array_size as *mut usize).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(array_size, 1);
        let mut bind_type: i32 = -1;
        assert_eq!(
            get_desc_field(
                ard,
                0,
                SQL_DESC_BIND_TYPE,
                (&mut bind_type as *mut i32).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(bind_type, 0);
        let mut pointer: *mut c_void = std::ptr::null_mut();
        for (field, slot) in [
            (SQL_DESC_ARRAY_STATUS_PTR, &mut pointer as *mut *mut c_void),
            (SQL_DESC_BIND_OFFSET_PTR, &mut pointer as *mut *mut c_void),
        ] {
            assert_eq!(
                get_desc_field(ard, 0, field, slot.cast(), 0, std::ptr::null_mut()),
                SQL_SUCCESS
            );
            assert!((*slot).is_null(), "header pointer {field}");
        }

        // An explicit descriptor reports the user allocation type.
        let mut explicit: SqlHandle = std::ptr::null_mut();
        assert_eq!(alloc(SQL_HANDLE_DESC, dbc, &mut explicit), SQL_SUCCESS);
        assert_eq!(
            get_desc_field(
                explicit,
                0,
                SQL_DESC_ALLOC_TYPE,
                (&mut small as *mut i16).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(small, SQL_DESC_ALLOC_USER as i16);
        // A header field ignores RecNumber: record 7 still reads the header.
        let mut explicit_count: i16 = -1;
        assert_eq!(
            get_desc_field(
                explicit,
                7,
                SQL_DESC_COUNT,
                (&mut explicit_count as *mut i16).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(explicit_count, 0);
        // A standalone explicit descriptor keeps its diagnostics on the
        // descriptor handle: grow it to one record, then read an unknown
        // record field.
        assert_eq!(
            set_desc_field(explicit, 0, SQL_DESC_COUNT, descriptor_integer(1), 0),
            SQL_SUCCESS
        );
        assert_eq!(
            get_desc_field(
                explicit,
                1,
                9999,
                (&mut small as *mut i16).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_ERROR
        );
        assert_eq!(
            &diagnostic_state(*get_diag_rec, SQL_HANDLE_DESC, explicit),
            b"HY091"
        );
        assert_eq!(free(SQL_HANDLE_DESC, explicit), SQL_SUCCESS);

        // An unset IPD or IRD rows-processed header is SQL_SUCCESS with the
        // null pointer. The reference types it SQLULEN * with an IRD/IPD null
        // default; the capture's HY091 is a documented deviation.
        for descriptor in [ipd, ird] {
            let mut rows_processed: *mut c_void = std::ptr::dangling_mut::<c_void>();
            assert_eq!(
                get_desc_field(
                    descriptor,
                    0,
                    SQL_DESC_ROWS_PROCESSED_PTR,
                    (&mut rows_processed as *mut *mut c_void).cast(),
                    0,
                    std::ptr::null_mut(),
                ),
                SQL_SUCCESS
            );
            assert!(rows_processed.is_null(), "rows processed default");
        }

        // The implicit descriptors cannot be freed directly.
        assert_eq!(free(SQL_HANDLE_DESC, ard), SQL_ERROR);
        assert_eq!(
            &diagnostic_state(*get_diag_rec, SQL_HANDLE_DESC, ard),
            b"HY017"
        );
        // ...and stay live.
        assert_eq!(
            get_desc_field(
                ard,
                0,
                SQL_DESC_COUNT,
                (&mut count as *mut i16).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );

        // An empty record list answers SQL_NO_DATA; a header read ignores the
        // record number, and a negative record number follows the captured
        // rules.
        assert_eq!(
            get_desc_field(
                ard,
                1,
                SQL_DESC_CONCISE_TYPE,
                (&mut small as *mut i16).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_NO_DATA
        );
        let mut header_count: i16 = -1;
        assert_eq!(
            get_desc_field(
                ard,
                7,
                SQL_DESC_COUNT,
                (&mut header_count as *mut i16).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(header_count, 0);
        assert_eq!(
            get_desc_field(
                ard,
                -1,
                SQL_DESC_CONCISE_TYPE,
                (&mut small as *mut i16).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_ERROR
        );
        assert_eq!(
            &diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            b"07009"
        );

        // The IRD rejects bookmark record 0 and reports HY007 before prepare.
        assert_eq!(
            get_desc_field(
                ird,
                0,
                SQL_DESC_CONCISE_TYPE,
                (&mut small as *mut i16).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_ERROR
        );
        assert_eq!(
            &diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            b"07009"
        );
        assert_eq!(
            get_desc_field(
                ird,
                1,
                SQL_DESC_CONCISE_TYPE,
                (&mut small as *mut i16).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_NO_DATA
        );
        assert_eq!(
            &diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            b"HY007"
        );
        // The implicit descriptor's own sink no longer holds the diagnostic.
        assert_eq!(
            diagnostic_return(*get_diag_rec, SQL_HANDLE_DESC, ird),
            SQL_NO_DATA
        );

        // Bind channel 1 before executing, then read the ARD binding fields.
        let mut target = [0u8; 32];
        let mut indicator: isize = 0;
        assert_eq!(
            bind_col(
                stmt,
                1,
                SQL_C_CHAR,
                target.as_mut_ptr().cast(),
                target.len() as isize,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        let mut octet: isize = -1;
        assert_eq!(
            get_desc_field(
                ard,
                1,
                SQL_DESC_OCTET_LENGTH,
                (&mut octet as *mut isize).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(octet, 32);
        assert_eq!(
            get_desc_field(
                ard,
                1,
                SQL_DESC_DATA_PTR,
                (&mut pointer as *mut *mut c_void).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert!(!pointer.is_null());
        assert_eq!(
            get_desc_field(
                ard,
                1,
                SQL_DESC_INDICATOR_PTR,
                (&mut pointer as *mut *mut c_void).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert!(!pointer.is_null());
        // An unknown field on a populated record is HY091.
        assert_eq!(
            get_desc_field(
                ard,
                1,
                9999,
                (&mut small as *mut i16).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_ERROR
        );
        assert_eq!(
            &diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            b"HY091"
        );

        // Execute a modeled query and read IRD record 1.
        let mut sql = b"select customer_id, name, country, created_at, credit_limit, active, \
                        rating from customers order by customer_id\0"
            .to_vec();
        assert_eq!(exec_direct(stmt, sql.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            get_desc_field(
                ird,
                1,
                SQL_DESC_CONCISE_TYPE,
                (&mut small as *mut i16).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(small, 4);
        let mut name = [0u8; 256];
        let mut name_length: i32 = 0;
        assert_eq!(
            get_desc_field(
                ird,
                1,
                SQL_DESC_NAME,
                name.as_mut_ptr().cast(),
                name.len() as i32,
                &mut name_length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(&name[..name_length as usize], b"customer_id");
        assert_eq!(name_length, 11);
        // A four-byte buffer truncates to "cus" and reports 01004.
        let mut short = [0u8; 4];
        let mut short_length: i32 = -1;
        assert_eq!(
            get_desc_field(
                ird,
                1,
                SQL_DESC_NAME,
                short.as_mut_ptr().cast(),
                4,
                &mut short_length,
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(&short, b"cus\0");
        assert_eq!(short_length, 11);
        assert_eq!(
            &diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            b"01004"
        );
        let mut return_code: i16 = -1;
        assert_eq!(
            get_diag_field(
                SQL_HANDLE_STMT,
                stmt,
                0,
                SQL_DIAG_RETURNCODE,
                (&mut return_code as *mut i16).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(return_code, SQL_SUCCESS_WITH_INFO);
        // A negative character buffer length is HY090.
        assert_eq!(
            get_desc_field(
                ird,
                1,
                SQL_DESC_NAME,
                name.as_mut_ptr().cast(),
                -1,
                &mut name_length,
            ),
            SQL_ERROR
        );
        assert_eq!(
            &diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            b"HY090"
        );

        // A parameter populates the APD and the IPD.
        let mut value: i32 = 0;
        let mut parameter_indicator: isize = 0;
        assert_eq!(
            bind_parameter(
                stmt,
                1,
                1,
                SQL_C_SLONG,
                4,
                10usize,
                0,
                (&mut value as *mut i32).cast(),
                4,
                &mut parameter_indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            get_desc_field(
                apd,
                1,
                SQL_DESC_CONCISE_TYPE,
                (&mut small as *mut i16).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(small, SQL_C_SLONG);
        assert_eq!(
            get_desc_field(
                apd,
                1,
                SQL_DESC_OCTET_LENGTH,
                (&mut octet as *mut isize).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(octet, 4);
        pointer = std::ptr::null_mut();
        assert_eq!(
            get_desc_field(
                apd,
                1,
                SQL_DESC_OCTET_LENGTH_PTR,
                (&mut pointer as *mut *mut c_void).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert!(!pointer.is_null());
        assert_eq!(
            get_desc_field(
                ipd,
                1,
                SQL_DESC_PARAMETER_TYPE,
                (&mut small as *mut i16).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(small, 1);

        // The implementation descriptors are read-only.
        assert_eq!(
            set_stmt_attr(stmt, SQL_ATTR_IMP_ROW_DESC, std::ptr::null_mut(), 0),
            SQL_ERROR
        );
        assert_eq!(
            &diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            b"HY017"
        );

        // Freeing the statement invalidates its implicit tokens.
        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!(
            get_desc_field(
                ird,
                1,
                SQL_DESC_CONCISE_TYPE,
                (&mut small as *mut i16).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_INVALID_HANDLE
        );

        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

/// `SQLGetDescRec` through the real DLL: the seven record fields, the
/// `SQL_DESC_OCTET_LENGTH` length rule, the IRD prepared-state gate, name
/// truncation, the bookmark/index rules, and the explicit-descriptor defaults.
#[test]
fn get_desc_rec_through_the_dll() {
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
    let prepare: Symbol<'_, PrepareFn> =
        unsafe { library.get(b"SQLPrepare\0") }.expect("SQLPrepare");
    let get_stmt_attr: Symbol<'_, GetAttrFn> =
        unsafe { library.get(b"SQLGetStmtAttr\0") }.expect("SQLGetStmtAttr");
    let set_desc_field: Symbol<'_, SetDescFieldFn> =
        unsafe { library.get(b"SQLSetDescField\0") }.expect("SQLSetDescField");
    let get_desc_rec: Symbol<'_, GetDescRecFn> =
        unsafe { library.get(b"SQLGetDescRec\0") }.expect("SQLGetDescRec");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut desc: SqlHandle = std::ptr::null_mut();

    // SAFETY: the driver owns whatever it allocates; every handle is freed
    // below (the descriptor and statement before the connection).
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
        assert_eq!(alloc(SQL_HANDLE_DESC, dbc, &mut desc), SQL_SUCCESS);

        let mut ird: SqlHandle = std::ptr::null_mut();
        assert_eq!(
            get_stmt_attr(
                stmt,
                SQL_ATTR_IMP_ROW_DESC,
                (&mut ird as *mut SqlHandle).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );

        let mut text: i16 = 0;
        let mut typ: i16 = 0;
        let mut sub: i16 = 0;
        let mut length: isize = 0;
        let mut precision: i16 = 0;
        let mut scale: i16 = 0;
        let mut nullable: i16 = 0;
        let mut name = [0u8; 64];

        // An IRD record before prepare is SQL_NO_DATA with HY007.
        assert_eq!(
            get_desc_rec(
                ird,
                1,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                &mut typ,
                &mut sub,
                &mut length,
                &mut precision,
                &mut scale,
                &mut nullable,
            ),
            SQL_NO_DATA
        );
        assert_eq!(
            &diagnostic_state(*get_diag_rec, SQL_HANDLE_DESC, ird),
            b"HY007"
        );

        let mut query = b"select customer_id, name from customers order by customer_id\0".to_vec();
        assert_eq!(prepare(stmt, query.as_mut_ptr(), -3), SQL_SUCCESS);

        // The prepared IRD's integer record: TypePtr 4, SubTypePtr 0,
        // LengthPtr 4 (SQL_DESC_OCTET_LENGTH), Precision 10, Nullable 0.
        assert_eq!(
            get_desc_rec(
                ird,
                1,
                name.as_mut_ptr(),
                name.len() as i16,
                &mut text,
                &mut typ,
                &mut sub,
                &mut length,
                &mut precision,
                &mut scale,
                &mut nullable,
            ),
            SQL_SUCCESS
        );
        assert_eq!(&name[..11], b"customer_id");
        assert_eq!(text, 11);
        assert_eq!(typ, 4);
        assert_eq!(sub, 0);
        assert_eq!(length, 4);
        assert_eq!(precision, 10);
        assert_eq!(scale, 0);
        assert_eq!(nullable, 0);

        // A short buffer truncates and warns 01004.
        name.fill(0);
        assert_eq!(
            get_desc_rec(
                ird,
                1,
                name.as_mut_ptr(),
                4,
                &mut text,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(&name[..4], b"cus\0");
        assert_eq!(text, 11);
        assert_eq!(
            &diagnostic_state(*get_diag_rec, SQL_HANDLE_DESC, ird),
            b"01004"
        );
        let mut return_code: i16 = -1;
        assert_eq!(
            get_diag_field(
                SQL_HANDLE_DESC,
                ird,
                0,
                SQL_DIAG_RETURNCODE,
                (&mut return_code as *mut i16).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(return_code, SQL_SUCCESS_WITH_INFO);

        // BufferLength 0 writes no text but still reports truncation.
        name.fill(0xAA);
        assert_eq!(
            get_desc_rec(
                ird,
                1,
                name.as_mut_ptr(),
                0,
                &mut text,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(text, 11);
        assert!(name.iter().all(|&byte| byte == 0xAA));

        // A negative character BufferLength is HY090.
        assert_eq!(
            get_desc_rec(
                ird,
                1,
                name.as_mut_ptr(),
                -1,
                &mut text,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_ERROR
        );
        assert_eq!(
            &diagnostic_state(*get_diag_rec, SQL_HANDLE_DESC, ird),
            b"HY090"
        );

        // Record 0 is the bookmark: rejected on the IRD, accepted on an
        // explicit descriptor; a negative record and a record past the count
        // are errors / SQL_NO_DATA.
        assert_eq!(
            get_desc_rec(
                ird,
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_ERROR
        );
        assert_eq!(
            get_desc_rec(
                desc,
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            get_desc_rec(
                desc,
                -1,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_ERROR
        );
        assert_eq!(
            get_desc_rec(
                desc,
                5,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_NO_DATA
        );

        // An unwritten explicit record reports SQL_C_DEFAULT (99); a written
        // one reads back its type and octet length.
        assert_eq!(
            set_desc_field(desc, 0, SQL_DESC_COUNT, descriptor_integer(2), 0,),
            SQL_SUCCESS
        );
        assert_eq!(
            get_desc_rec(
                desc,
                2,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                &mut typ,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(typ, 99);

        assert_eq!(
            set_desc_field(desc, 1, SQL_DESC_CONCISE_TYPE, descriptor_integer(4), 0,),
            SQL_SUCCESS
        );
        assert_eq!(
            set_desc_field(desc, 1, SQL_DESC_OCTET_LENGTH, descriptor_integer(4), 0,),
            SQL_SUCCESS
        );
        assert_eq!(
            get_desc_rec(
                desc,
                1,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                &mut typ,
                &mut sub,
                &mut length,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(typ, 4);
        assert_eq!(sub, 0);
        assert_eq!(length, 4);

        // A null descriptor handle and a statement handle are invalid.
        assert_eq!(
            get_desc_rec(
                std::ptr::null_mut(),
                1,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            get_desc_rec(
                stmt,
                1,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_INVALID_HANDLE
        );

        assert_eq!(free(SQL_HANDLE_DESC, desc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

/// `SQLGetDescRecW` through the real DLL: a UTF-16LE name counted in
/// `SQLWCHAR` units, unit-boundary truncation (zero and odd lengths), the
/// bookmark/record guards, explicit-descriptor round trip, and handle errors.
#[test]
fn get_desc_rec_w_through_the_dll() {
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
    let prepare: Symbol<'_, PrepareFn> =
        unsafe { library.get(b"SQLPrepare\0") }.expect("SQLPrepare");
    let get_stmt_attr: Symbol<'_, GetAttrFn> =
        unsafe { library.get(b"SQLGetStmtAttr\0") }.expect("SQLGetStmtAttr");
    let set_desc_field: Symbol<'_, SetDescFieldFn> =
        unsafe { library.get(b"SQLSetDescField\0") }.expect("SQLSetDescField");
    let get_desc_rec_w: Symbol<'_, GetDescRecWFn> =
        unsafe { library.get(b"SQLGetDescRecW\0") }.expect("SQLGetDescRecW");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut desc: SqlHandle = std::ptr::null_mut();

    // SAFETY: the driver owns whatever it allocates; every handle is freed
    // below (the descriptor and statement before the connection).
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
        assert_eq!(alloc(SQL_HANDLE_DESC, dbc, &mut desc), SQL_SUCCESS);

        let mut ird: SqlHandle = std::ptr::null_mut();
        assert_eq!(
            get_stmt_attr(
                stmt,
                SQL_ATTR_IMP_ROW_DESC,
                (&mut ird as *mut SqlHandle).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );

        let mut text: i16 = 0;
        let mut typ: i16 = 0;
        let mut sub: i16 = 0;
        let mut length: isize = 0;
        let mut precision: i16 = 0;
        let mut scale: i16 = 0;
        let mut nullable: i16 = 0;
        let mut name = [0u16; 64];

        // An IRD record before prepare is SQL_NO_DATA with HY007.
        assert_eq!(
            get_desc_rec_w(
                ird,
                1,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                &mut typ,
                &mut sub,
                &mut length,
                &mut precision,
                &mut scale,
                &mut nullable,
            ),
            SQL_NO_DATA
        );
        assert_eq!(
            &diagnostic_state(*get_diag_rec, SQL_HANDLE_DESC, ird),
            b"HY007"
        );

        let mut query = b"select customer_id, name from customers order by customer_id\0".to_vec();
        assert_eq!(prepare(stmt, query.as_mut_ptr(), -3), SQL_SUCCESS);

        // The prepared IRD's integer record: the name is counted in units.
        assert_eq!(
            get_desc_rec_w(
                ird,
                1,
                name.as_mut_ptr(),
                name.len() as i16,
                &mut text,
                &mut typ,
                &mut sub,
                &mut length,
                &mut precision,
                &mut scale,
                &mut nullable,
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            &name[..11],
            "customer_id".encode_utf16().collect::<Vec<_>>().as_slice()
        );
        assert_eq!(name[11], 0);
        assert_eq!(text, 11);
        assert_eq!(typ, 4);
        assert_eq!(sub, 0);
        assert_eq!(length, 4);
        assert_eq!(precision, 10);
        assert_eq!(scale, 0);
        assert_eq!(nullable, 0);

        // Four units hold three and warn 01004; the untruncated count is 11.
        name.fill(0);
        assert_eq!(
            get_desc_rec_w(
                ird,
                1,
                name.as_mut_ptr(),
                4,
                &mut text,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(&name[..4], &[b'c' as u16, b'u' as u16, b's' as u16, 0]);
        assert_eq!(text, 11);
        assert_eq!(
            &diagnostic_state(*get_diag_rec, SQL_HANDLE_DESC, ird),
            b"01004"
        );
        let mut return_code: i16 = -1;
        assert_eq!(
            get_diag_field(
                SQL_HANDLE_DESC,
                ird,
                0,
                SQL_DIAG_RETURNCODE,
                (&mut return_code as *mut i16).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(return_code, SQL_SUCCESS_WITH_INFO);

        // Zero length writes no text but warns; an odd seven-unit buffer keeps
        // six whole units ("custom").
        name.fill(0xAAAA);
        assert_eq!(
            get_desc_rec_w(
                ird,
                1,
                name.as_mut_ptr(),
                0,
                &mut text,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(text, 11);
        assert!(name.iter().all(|&unit| unit == 0xAAAA));

        assert_eq!(
            get_desc_rec_w(
                ird,
                1,
                name.as_mut_ptr(),
                7,
                &mut text,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(
            &name[..7],
            &"custom".encode_utf16().chain([0]).collect::<Vec<_>>()[..]
        );
        assert_eq!(text, 11);

        // A null Name writes no text but still reports the unit count.
        name.fill(0);
        assert_eq!(
            get_desc_rec_w(
                ird,
                1,
                std::ptr::null_mut(),
                64,
                &mut text,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(text, 11);

        // A negative unit count is HY090.
        assert_eq!(
            get_desc_rec_w(
                ird,
                1,
                name.as_mut_ptr(),
                -1,
                &mut text,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_ERROR
        );
        assert_eq!(
            &diagnostic_state(*get_diag_rec, SQL_HANDLE_DESC, ird),
            b"HY090"
        );

        // Record 0 is the bookmark: rejected on the IRD, accepted on an
        // explicit descriptor; a negative record and a record past the count
        // are errors / SQL_NO_DATA.
        assert_eq!(
            get_desc_rec_w(
                ird,
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_ERROR
        );
        assert_eq!(
            get_desc_rec_w(
                desc,
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            get_desc_rec_w(
                desc,
                -1,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_ERROR
        );
        assert_eq!(
            get_desc_rec_w(
                desc,
                5,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_NO_DATA
        );

        // An unwritten explicit record reports SQL_C_DEFAULT (99); a written
        // one reads back its type and octet length.
        assert_eq!(
            set_desc_field(desc, 0, SQL_DESC_COUNT, descriptor_integer(2), 0,),
            SQL_SUCCESS
        );
        assert_eq!(
            get_desc_rec_w(
                desc,
                2,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                &mut typ,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(typ, 99);

        assert_eq!(
            set_desc_field(desc, 1, SQL_DESC_CONCISE_TYPE, descriptor_integer(4), 0,),
            SQL_SUCCESS
        );
        assert_eq!(
            set_desc_field(desc, 1, SQL_DESC_OCTET_LENGTH, descriptor_integer(4), 0,),
            SQL_SUCCESS
        );
        assert_eq!(
            get_desc_rec_w(
                desc,
                1,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                &mut typ,
                &mut sub,
                &mut length,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(typ, 4);
        assert_eq!(sub, 0);
        assert_eq!(length, 4);

        // A null descriptor handle and a statement handle are invalid.
        assert_eq!(
            get_desc_rec_w(
                std::ptr::null_mut(),
                1,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            get_desc_rec_w(
                stmt,
                1,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_INVALID_HANDLE
        );

        assert_eq!(free(SQL_HANDLE_DESC, desc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

/// `SQLSetDescRec` through the real DLL: the fields it writes in one call,
/// `SQL_DESC_COUNT` growth, a null `DataPtr` unbind, and the `07009`/`HY016`
/// rejects.
#[test]
fn set_desc_rec_through_the_dll() {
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
    let get_stmt_attr: Symbol<'_, GetAttrFn> =
        unsafe { library.get(b"SQLGetStmtAttr\0") }.expect("SQLGetStmtAttr");
    let set_desc_rec: Symbol<'_, SetDescRecFn> =
        unsafe { library.get(b"SQLSetDescRec\0") }.expect("SQLSetDescRec");
    let set_desc_field: Symbol<'_, SetDescFieldFn> =
        unsafe { library.get(b"SQLSetDescField\0") }.expect("SQLSetDescField");
    let set_desc_field_w: Symbol<'_, SetDescFieldWFn> =
        unsafe { library.get(b"SQLSetDescFieldW\0") }.expect("SQLSetDescFieldW");
    let get_desc_field: Symbol<'_, GetDescFieldFn> =
        unsafe { library.get(b"SQLGetDescField\0") }.expect("SQLGetDescField");
    let get_desc_rec: Symbol<'_, GetDescRecFn> =
        unsafe { library.get(b"SQLGetDescRec\0") }.expect("SQLGetDescRec");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut desc: SqlHandle = std::ptr::null_mut();

    // SAFETY: the driver owns whatever it allocates; every handle is freed
    // below (the statement and descriptor before the connection).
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
        assert_eq!(alloc(SQL_HANDLE_DESC, dbc, &mut desc), SQL_SUCCESS);

        let numeric = |desc: SqlHandle, rec: i16, field: u16| -> (SqlReturn, isize) {
            let mut value: isize = 0;
            let code = get_desc_field(
                desc,
                rec,
                field,
                (&mut value as *mut isize).cast(),
                0,
                std::ptr::null_mut(),
            );
            (code, value)
        };
        let pointer = |desc: SqlHandle, rec: i16, field: u16| -> (SqlReturn, bool) {
            let mut value: *mut c_void = std::ptr::null_mut();
            let code = get_desc_field(
                desc,
                rec,
                field,
                (&mut value as *mut *mut c_void).cast(),
                0,
                std::ptr::null_mut(),
            );
            (code, !value.is_null())
        };

        let mut data = [0u8; 8];
        let mut indicator: isize = 0;
        let mut octet_length: isize = 0;
        let data_ptr = data.as_mut_ptr().cast::<c_void>();
        let indicator_ptr = &mut indicator as *mut isize;
        let octet_length_ptr = &mut octet_length as *mut isize;

        // The IPD's fixed-size check uses the record's effective concise type:
        // a verbose SQL_DATETIME with SQL_CODE_TIMESTAMP and the 16-byte
        // timestamp length passes.
        let mut ipd: SqlHandle = std::ptr::null_mut();
        assert_eq!(
            get_stmt_attr(
                stmt,
                SQL_ATTR_IMP_PARAM_DESC,
                (&mut ipd as *mut SqlHandle).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            set_desc_rec(
                ipd,
                1,
                SQL_DATETIME,
                3,
                16,
                0,
                0,
                data_ptr,
                octet_length_ptr,
                indicator_ptr,
            ),
            SQL_SUCCESS
        );
        assert_eq!(numeric(ipd, 1, SQL_DESC_TYPE), (SQL_SUCCESS, 9));
        assert_eq!(numeric(ipd, 1, SQL_DESC_CONCISE_TYPE), (SQL_SUCCESS, 93));
        assert_eq!(
            numeric(ipd, 1, SQL_DESC_DATETIME_INTERVAL_CODE),
            (SQL_SUCCESS, 3)
        );
        assert_eq!(numeric(ipd, 1, SQL_DESC_OCTET_LENGTH), (SQL_SUCCESS, 16));

        // One call writes the type, byte length, and three pointers.
        assert_eq!(
            set_desc_rec(
                desc,
                1,
                SQL_C_CHAR,
                0,
                32,
                0,
                0,
                data_ptr,
                octet_length_ptr,
                indicator_ptr,
            ),
            SQL_SUCCESS
        );
        assert_eq!(numeric(desc, 0, SQL_DESC_COUNT), (SQL_SUCCESS, 1));
        assert_eq!(numeric(desc, 1, SQL_DESC_TYPE), (SQL_SUCCESS, 1));
        assert_eq!(numeric(desc, 1, SQL_DESC_CONCISE_TYPE), (SQL_SUCCESS, 1));
        assert_eq!(numeric(desc, 1, SQL_DESC_OCTET_LENGTH), (SQL_SUCCESS, 32));
        assert_eq!(pointer(desc, 1, SQL_DESC_DATA_PTR), (SQL_SUCCESS, true));
        assert_eq!(
            pointer(desc, 1, SQL_DESC_INDICATOR_PTR),
            (SQL_SUCCESS, true)
        );
        assert_eq!(
            pointer(desc, 1, SQL_DESC_OCTET_LENGTH_PTR),
            (SQL_SUCCESS, true)
        );

        // Precision and scale are stored for a numeric type.
        assert_eq!(
            set_desc_rec(
                desc,
                1,
                SQL_C_NUMERIC,
                0,
                16,
                10,
                2,
                data_ptr,
                octet_length_ptr,
                indicator_ptr,
            ),
            SQL_SUCCESS
        );
        assert_eq!(numeric(desc, 1, SQL_DESC_TYPE), (SQL_SUCCESS, 2));
        assert_eq!(numeric(desc, 1, SQL_DESC_OCTET_LENGTH), (SQL_SUCCESS, 16));
        assert_eq!(numeric(desc, 1, SQL_DESC_PRECISION), (SQL_SUCCESS, 10));
        assert_eq!(numeric(desc, 1, SQL_DESC_SCALE), (SQL_SUCCESS, 2));

        // A verbose SQL_DATETIME Type stores SubType as
        // SQL_DESC_DATETIME_INTERVAL_CODE and derives SQL_TYPE_TIMESTAMP.
        assert_eq!(
            set_desc_rec(
                desc,
                1,
                SQL_DATETIME,
                3,
                16,
                0,
                0,
                data_ptr,
                octet_length_ptr,
                indicator_ptr,
            ),
            SQL_SUCCESS
        );
        assert_eq!(numeric(desc, 1, SQL_DESC_TYPE), (SQL_SUCCESS, 9));
        assert_eq!(numeric(desc, 1, SQL_DESC_CONCISE_TYPE), (SQL_SUCCESS, 93));
        assert_eq!(
            numeric(desc, 1, SQL_DESC_DATETIME_INTERVAL_CODE),
            (SQL_SUCCESS, 3)
        );
        assert_eq!(numeric(desc, 1, SQL_DESC_OCTET_LENGTH), (SQL_SUCCESS, 16));

        // SQL_DATETIME + SubType SQL_CODE_TIMESTAMP reads back the same type,
        // subtype, and octet length through SQLGetDescRec.
        let mut rec_type: i16 = 0;
        let mut rec_sub: i16 = 0;
        let mut rec_length: isize = 0;
        assert_eq!(
            get_desc_rec(
                desc,
                1,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                &mut rec_type,
                &mut rec_sub,
                &mut rec_length,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(rec_type, SQL_DATETIME);
        assert_eq!(rec_sub, 3);
        assert_eq!(rec_length, 16);

        // SQL_INTERVAL + SubType SQL_CODE_YEAR derives SQL_INTERVAL_YEAR.
        assert_eq!(
            set_desc_rec(
                desc,
                1,
                SQL_INTERVAL,
                1,
                4,
                0,
                0,
                data_ptr,
                octet_length_ptr,
                indicator_ptr,
            ),
            SQL_SUCCESS
        );
        assert_eq!(numeric(desc, 1, SQL_DESC_TYPE), (SQL_SUCCESS, 10));
        assert_eq!(numeric(desc, 1, SQL_DESC_CONCISE_TYPE), (SQL_SUCCESS, 101));
        assert_eq!(
            numeric(desc, 1, SQL_DESC_DATETIME_INTERVAL_CODE),
            (SQL_SUCCESS, 1)
        );
        assert_eq!(numeric(desc, 1, SQL_DESC_OCTET_LENGTH), (SQL_SUCCESS, 4));

        // A non-datetime rewrite clears SQL_DESC_DATETIME_INTERVAL_CODE, and
        // SQLGetDescRec reports SubTypePtr 0.
        assert_eq!(
            set_desc_rec(
                desc,
                1,
                SQL_C_CHAR,
                0,
                32,
                0,
                0,
                data_ptr,
                octet_length_ptr,
                indicator_ptr,
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            numeric(desc, 1, SQL_DESC_DATETIME_INTERVAL_CODE),
            (SQL_SUCCESS, 0)
        );
        assert_eq!(numeric(desc, 1, SQL_DESC_TYPE), (SQL_SUCCESS, 1));
        assert_eq!(numeric(desc, 1, SQL_DESC_CONCISE_TYPE), (SQL_SUCCESS, 1));
        let mut rec_type: i16 = 0;
        let mut rec_sub: i16 = 0;
        assert_eq!(
            get_desc_rec(
                desc,
                1,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                &mut rec_type,
                &mut rec_sub,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(rec_type, SQL_C_CHAR);
        assert_eq!(rec_sub, 0);

        // SQLSetDescField distinguishes the verbose SQL_INTERVAL (10) from the
        // concise SQL_TIME/SQL_C_TIME (10) by argument position: a verbose
        // SQL_DESC_TYPE write derives the interval concise type from the
        // subcode, while a concise SQL_DESC_CONCISE_TYPE write reports
        // SQL_DATETIME and subcode 2.
        assert_eq!(
            set_desc_field(
                desc,
                1,
                SQL_DESC_DATETIME_INTERVAL_CODE,
                descriptor_integer(1),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            set_desc_field(desc, 1, SQL_DESC_TYPE, descriptor_integer(10), 0),
            SQL_SUCCESS
        );
        assert_eq!(
            numeric(desc, 1, SQL_DESC_TYPE),
            (SQL_SUCCESS, isize::from(SQL_INTERVAL))
        );
        assert_eq!(numeric(desc, 1, SQL_DESC_CONCISE_TYPE), (SQL_SUCCESS, 101));
        assert_eq!(
            numeric(desc, 1, SQL_DESC_DATETIME_INTERVAL_CODE),
            (SQL_SUCCESS, 1)
        );
        assert_eq!(
            set_desc_field(desc, 1, SQL_DESC_CONCISE_TYPE, descriptor_integer(10), 0),
            SQL_SUCCESS
        );
        assert_eq!(
            numeric(desc, 1, SQL_DESC_TYPE),
            (SQL_SUCCESS, isize::from(SQL_DATETIME))
        );
        assert_eq!(
            numeric(desc, 1, SQL_DESC_CONCISE_TYPE),
            (SQL_SUCCESS, isize::from(SQL_TIME))
        );
        assert_eq!(
            numeric(desc, 1, SQL_DESC_DATETIME_INTERVAL_CODE),
            (SQL_SUCCESS, 2)
        );

        // SQL_DESC_TYPE rejects the concise datetime and interval types with
        // HY021 (the reference's SQL_DESC_TYPE rule). The verbose SQL_DATETIME
        // (9) and SQL_INTERVAL (10) stay accepted in this argument position,
        // and non-datetime concise types stay accepted.
        let state = |handle: SqlHandle| diagnostic_state(*get_diag_rec, SQL_HANDLE_DESC, handle);
        let mut ard: SqlHandle = std::ptr::null_mut();
        let mut apd: SqlHandle = std::ptr::null_mut();
        let mut ird: SqlHandle = std::ptr::null_mut();
        for (attribute, slot) in [
            (SQL_ATTR_APP_ROW_DESC, &mut ard as *mut SqlHandle),
            (SQL_ATTR_APP_PARAM_DESC, &mut apd as *mut SqlHandle),
            (SQL_ATTR_IMP_ROW_DESC, &mut ird as *mut SqlHandle),
        ] {
            assert_eq!(
                get_stmt_attr(stmt, attribute, slot.cast(), 0, std::ptr::null_mut()),
                SQL_SUCCESS
            );
            assert!(!(*slot).is_null(), "attribute {attribute} handle");
        }
        let concise_datetime_and_interval = [
            SQL_TIMESTAMP,
            SQL_TYPE_DATE,
            SQL_TYPE_TIME,
            SQL_TYPE_TIMESTAMP,
            101,
            102,
            103,
            104,
            105,
            106,
            107,
            108,
            109,
            110,
            111,
            112,
            113,
        ];
        for handle in [desc, ard, apd, ipd] {
            for type_code in concise_datetime_and_interval {
                assert_eq!(
                    set_desc_field(
                        handle,
                        1,
                        SQL_DESC_TYPE,
                        descriptor_integer(isize::from(type_code)),
                        0,
                    ),
                    SQL_ERROR,
                    "record SQL_DESC_TYPE {type_code}"
                );
                assert_eq!(state(handle), *b"HY021", "record SQL_DESC_TYPE {type_code}");
            }
        }
        // The bookmark record 0 path on the explicit descriptor and the ARD.
        for handle in [desc, ard] {
            for type_code in concise_datetime_and_interval {
                assert_eq!(
                    set_desc_field(
                        handle,
                        0,
                        SQL_DESC_TYPE,
                        descriptor_integer(isize::from(type_code)),
                        0,
                    ),
                    SQL_ERROR,
                    "bookmark SQL_DESC_TYPE {type_code}"
                );
                assert_eq!(
                    state(handle),
                    *b"HY021",
                    "bookmark SQL_DESC_TYPE {type_code}"
                );
            }
        }
        // Verbose SQL_DATETIME (9) and SQL_INTERVAL (10) stay accepted.
        for handle in [desc, ard] {
            for rec in [0, 1] {
                for type_code in [SQL_DATETIME, SQL_INTERVAL] {
                    assert_eq!(
                        set_desc_field(
                            handle,
                            rec,
                            SQL_DESC_TYPE,
                            descriptor_integer(isize::from(type_code)),
                            0,
                        ),
                        SQL_SUCCESS,
                        "verbose SQL_DESC_TYPE {type_code} at record {rec}"
                    );
                }
            }
        }
        // Non-datetime concise types stay accepted.
        for rec in [0, 1] {
            assert_eq!(
                set_desc_field(
                    desc,
                    rec,
                    SQL_DESC_TYPE,
                    descriptor_integer(isize::from(SQL_C_SLONG)),
                    0,
                ),
                SQL_SUCCESS,
                "non-datetime SQL_DESC_TYPE at record {rec}"
            );
        }
        // The wide entrypoint shares the set path.
        assert_eq!(
            set_desc_field_w(
                desc,
                1,
                SQL_DESC_TYPE,
                descriptor_integer(isize::from(SQL_TYPE_DATE)),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(state(desc), *b"HY021");
        // Error precedence: IRD is HY016; APD/IPD record 0 is 07009.
        assert_eq!(
            set_desc_field(
                ird,
                1,
                SQL_DESC_TYPE,
                descriptor_integer(isize::from(SQL_TYPE_DATE)),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(state(ird), *b"HY016");
        for handle in [apd, ipd] {
            assert_eq!(
                set_desc_field(
                    handle,
                    0,
                    SQL_DESC_TYPE,
                    descriptor_integer(isize::from(SQL_TYPE_DATE)),
                    0,
                ),
                SQL_ERROR
            );
            assert_eq!(state(handle), *b"07009");
        }

        // A null DataPtr releases the record and shrinks the count.
        assert_eq!(
            set_desc_rec(
                desc,
                1,
                SQL_C_CHAR,
                0,
                32,
                0,
                0,
                std::ptr::null_mut(),
                octet_length_ptr,
                indicator_ptr,
            ),
            SQL_SUCCESS
        );
        assert_eq!(numeric(desc, 0, SQL_DESC_COUNT), (SQL_SUCCESS, 0));
        assert_eq!(numeric(desc, 1, SQL_DESC_TYPE).0, SQL_NO_DATA);

        // A record past the count grows SQL_DESC_COUNT to it.
        assert_eq!(
            set_desc_rec(
                desc,
                3,
                SQL_C_CHAR,
                0,
                8,
                0,
                0,
                data_ptr,
                octet_length_ptr,
                indicator_ptr,
            ),
            SQL_SUCCESS
        );
        assert_eq!(numeric(desc, 0, SQL_DESC_COUNT), (SQL_SUCCESS, 3));
        assert_eq!(numeric(desc, 3, SQL_DESC_TYPE), (SQL_SUCCESS, 1));

        // A negative record is 07009.
        assert_eq!(
            set_desc_rec(
                desc,
                -1,
                SQL_C_CHAR,
                0,
                32,
                0,
                0,
                data_ptr,
                octet_length_ptr,
                indicator_ptr,
            ),
            SQL_ERROR
        );
        assert_eq!(
            &diagnostic_state(*get_diag_rec, SQL_HANDLE_DESC, desc),
            b"07009"
        );

        // An IRD is HY016.
        let mut ird: SqlHandle = std::ptr::null_mut();
        assert_eq!(
            get_stmt_attr(
                stmt,
                SQL_ATTR_IMP_ROW_DESC,
                (&mut ird as *mut SqlHandle).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            set_desc_rec(
                ird,
                1,
                SQL_C_CHAR,
                0,
                32,
                0,
                0,
                data_ptr,
                octet_length_ptr,
                indicator_ptr,
            ),
            SQL_ERROR
        );
        assert_eq!(
            &diagnostic_state(*get_diag_rec, SQL_HANDLE_DESC, ird),
            b"HY016"
        );

        // A null descriptor and a statement handle are invalid.
        assert_eq!(
            set_desc_rec(
                std::ptr::null_mut(),
                1,
                SQL_C_CHAR,
                0,
                32,
                0,
                0,
                data_ptr,
                octet_length_ptr,
                indicator_ptr,
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            set_desc_rec(
                stmt,
                1,
                SQL_C_CHAR,
                0,
                32,
                0,
                0,
                data_ptr,
                octet_length_ptr,
                indicator_ptr,
            ),
            SQL_INVALID_HANDLE
        );

        assert_eq!(free(SQL_HANDLE_DESC, desc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

/// `SQLCopyDesc` through the real DLL: header and record fields replace the
/// target's, `SQL_DESC_ALLOC_TYPE` stays the target's, an IRD target is
/// `HY016`, an unprepared IRD source is `HY007` on the target, and a null
/// source is `SQL_INVALID_HANDLE` with no diagnostic.
#[test]
fn copy_desc_through_the_dll() {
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
    let get_stmt_attr: Symbol<'_, GetAttrFn> =
        unsafe { library.get(b"SQLGetStmtAttr\0") }.expect("SQLGetStmtAttr");
    let get_desc_field: Symbol<'_, GetDescFieldFn> =
        unsafe { library.get(b"SQLGetDescField\0") }.expect("SQLGetDescField");
    let set_desc_field: Symbol<'_, SetDescFieldFn> =
        unsafe { library.get(b"SQLSetDescField\0") }.expect("SQLSetDescField");
    let copy_desc: Symbol<'_, CopyDescFn> =
        unsafe { library.get(b"SQLCopyDesc\0") }.expect("SQLCopyDesc");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut source: SqlHandle = std::ptr::null_mut();
    let mut target: SqlHandle = std::ptr::null_mut();

    // SAFETY: the driver owns whatever it allocates; every handle is freed
    // below (children before parents).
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
        assert_eq!(alloc(SQL_HANDLE_DESC, dbc, &mut source), SQL_SUCCESS);
        assert_eq!(alloc(SQL_HANDLE_DESC, dbc, &mut target), SQL_SUCCESS);

        // Seed the source's header and record 1, and pre-set the target so the
        // copy has something to overwrite.
        assert_eq!(
            set_desc_field(source, 0, SQL_DESC_COUNT, descriptor_integer(1), 0),
            SQL_SUCCESS
        );
        assert_eq!(
            set_desc_field(source, 0, SQL_DESC_ARRAY_SIZE, descriptor_integer(4), 0),
            SQL_SUCCESS
        );
        assert_eq!(
            set_desc_field(source, 1, SQL_DESC_CONCISE_TYPE, descriptor_integer(1), 0),
            SQL_SUCCESS
        );
        assert_eq!(
            set_desc_field(source, 1, SQL_DESC_OCTET_LENGTH, descriptor_integer(32), 0),
            SQL_SUCCESS
        );
        assert_eq!(
            set_desc_field(target, 0, SQL_DESC_ARRAY_SIZE, descriptor_integer(7), 0),
            SQL_SUCCESS
        );
        assert_eq!(
            set_desc_field(target, 1, SQL_DESC_CONCISE_TYPE, descriptor_integer(-16), 0),
            SQL_SUCCESS
        );

        assert_eq!(copy_desc(source, target), SQL_SUCCESS);

        let mut alloc_type: isize = 0;
        assert_eq!(
            get_desc_field(
                target,
                0,
                SQL_DESC_ALLOC_TYPE,
                (&mut alloc_type as *mut isize).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc_type, SQL_DESC_ALLOC_USER);

        let mut count: isize = 0;
        assert_eq!(
            get_desc_field(
                target,
                0,
                SQL_DESC_COUNT,
                (&mut count as *mut isize).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(count, 1);
        let mut array_size: usize = 0;
        assert_eq!(
            get_desc_field(
                target,
                0,
                SQL_DESC_ARRAY_SIZE,
                (&mut array_size as *mut usize).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(array_size, 4);
        let mut concise_type: isize = 0;
        assert_eq!(
            get_desc_field(
                target,
                1,
                SQL_DESC_CONCISE_TYPE,
                (&mut concise_type as *mut isize).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(concise_type, 1);
        let mut octet_length: isize = 0;
        assert_eq!(
            get_desc_field(
                target,
                1,
                SQL_DESC_OCTET_LENGTH,
                (&mut octet_length as *mut isize).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(octet_length, 32);

        // A null source is an invalid handle and posts no SQLSTATE.
        assert_eq!(copy_desc(std::ptr::null_mut(), target), SQL_INVALID_HANDLE);
        let mut state = [0u8; 5];
        let mut native_error: i32 = 0;
        let mut message = [0u8; 64];
        let mut message_length: i16 = 0;
        assert_eq!(
            (*get_diag_rec)(
                SQL_HANDLE_DESC,
                target,
                1,
                state.as_mut_ptr(),
                &mut native_error,
                message.as_mut_ptr(),
                message.len() as i16,
                &mut message_length,
            ),
            SQL_NO_DATA
        );

        // An IRD cannot be a target; an unprepared IRD cannot be a source.
        let mut ird: SqlHandle = std::ptr::null_mut();
        assert_eq!(
            get_stmt_attr(
                stmt,
                SQL_ATTR_IMP_ROW_DESC,
                (&mut ird as *mut SqlHandle).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(copy_desc(source, ird), SQL_ERROR);
        assert_eq!(
            &diagnostic_state(*get_diag_rec, SQL_HANDLE_DESC, ird),
            b"HY016"
        );
        assert_eq!(copy_desc(ird, target), SQL_ERROR);
        assert_eq!(
            &diagnostic_state(*get_diag_rec, SQL_HANDLE_DESC, target),
            b"HY007"
        );

        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DESC, target), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DESC, source), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

/// `SQLCopyDesc` ARD-to-APD then `SQLExecute` through the real DLL: the copied
/// record becomes an executable parameter, so the fetched customer id (3)
/// drives the parameterized lookup and the result is "Carol".
#[test]
fn copy_desc_ard_to_apd_executes_through_the_dll() {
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
    let exec_direct: Symbol<'_, ExecDirectFn> =
        unsafe { library.get(b"SQLExecDirect\0") }.expect("SQLExecDirect");
    let prepare: Symbol<'_, PrepareFn> =
        unsafe { library.get(b"SQLPrepare\0") }.expect("SQLPrepare");
    let execute: Symbol<'_, ExecuteFn> =
        unsafe { library.get(b"SQLExecute\0") }.expect("SQLExecute");
    let bind_parameter: Symbol<'_, BindParameterFn> =
        unsafe { library.get(b"SQLBindParameter\0") }.expect("SQLBindParameter");
    let bind_col: Symbol<'_, BindColFn> =
        unsafe { library.get(b"SQLBindCol\0") }.expect("SQLBindCol");
    let fetch: Symbol<'_, FetchFn> = unsafe { library.get(b"SQLFetch\0") }.expect("SQLFetch");
    let close_cursor: Symbol<'_, CloseCursorFn> =
        unsafe { library.get(b"SQLCloseCursor\0") }.expect("SQLCloseCursor");
    let copy_desc: Symbol<'_, CopyDescFn> =
        unsafe { library.get(b"SQLCopyDesc\0") }.expect("SQLCopyDesc");
    let get_stmt_attr: Symbol<'_, GetAttrFn> =
        unsafe { library.get(b"SQLGetStmtAttr\0") }.expect("SQLGetStmtAttr");
    let get_data: Symbol<'_, GetDataFn> =
        unsafe { library.get(b"SQLGetData\0") }.expect("SQLGetData");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut stmt2: SqlHandle = std::ptr::null_mut();

    // SAFETY: the driver owns whatever it allocates; every handle is freed
    // below (children before parents).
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
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt2), SQL_SUCCESS);

        // stmt2 fetches customer ids into a bound buffer; the third fetch
        // leaves 3 there for the copied binding to execute.
        let mut fetch_sql = b"select customer_id from customers order by customer_id\0".to_vec();
        assert_eq!(exec_direct(stmt2, fetch_sql.as_mut_ptr(), -3), SQL_SUCCESS);
        let mut customer_id: i32 = 0;
        let mut fetch_indicator: isize = 0;
        assert_eq!(
            bind_col(
                stmt2,
                1,
                SQL_C_SLONG,
                (&mut customer_id as *mut i32).cast(),
                4,
                &mut fetch_indicator,
            ),
            SQL_SUCCESS
        );
        for expected in [1i32, 2, 3] {
            assert_eq!(fetch(stmt2), SQL_SUCCESS, "fetch {expected}");
            assert_eq!(customer_id, expected);
            assert_eq!(fetch_indicator, 4);
        }
        assert_eq!(close_cursor(stmt2), SQL_SUCCESS);

        // Prepare the lookup and seed the APD with value 1; the copy retains
        // this SQL side but replaces the C-side buffer with stmt2's fetched 3.
        let mut lookup = b"select name from customers where customer_id = ?\0".to_vec();
        assert_eq!(prepare(stmt, lookup.as_mut_ptr(), -3), SQL_SUCCESS);
        let mut seed: i32 = 1;
        let mut seed_indicator: isize = 4;
        assert_eq!(
            bind_parameter(
                stmt,
                1,
                1,
                SQL_C_SLONG,
                SQL_INTEGER,
                10,
                0,
                (&mut seed as *mut i32).cast(),
                4,
                &mut seed_indicator,
            ),
            SQL_SUCCESS
        );

        let mut ard2: SqlHandle = std::ptr::null_mut();
        assert_eq!(
            get_stmt_attr(
                stmt2,
                SQL_ATTR_APP_ROW_DESC,
                (&mut ard2 as *mut SqlHandle).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        let mut apd: SqlHandle = std::ptr::null_mut();
        assert_eq!(
            get_stmt_attr(
                stmt,
                SQL_ATTR_APP_PARAM_DESC,
                (&mut apd as *mut SqlHandle).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );

        assert_eq!(copy_desc(ard2, apd), SQL_SUCCESS);
        assert_eq!(execute(stmt), SQL_SUCCESS);
        assert_eq!(fetch(stmt), SQL_SUCCESS);

        let mut text = [0u8; 16];
        let mut text_length: isize = 0;
        assert_eq!(
            get_data(
                stmt,
                1,
                SQL_C_CHAR,
                text.as_mut_ptr().cast(),
                text.len() as isize,
                &mut text_length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(text_length, 5);
        assert_eq!(&text[..6], b"Carol\0");

        assert_eq!(free(SQL_HANDLE_STMT, stmt2), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

/// `SQLGetDescFieldW` through the real DLL: UTF-16LE output, byte-counted
/// `BufferLength`/`StringLengthPtr`, whole-unit truncation (odd lengths
/// tolerated), a null `ValuePtr`, and numeric parity.
#[test]
fn get_desc_field_w_through_the_dll() {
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
    let get_stmt_attr: Symbol<'_, GetAttrFn> =
        unsafe { library.get(b"SQLGetStmtAttr\0") }.expect("SQLGetStmtAttr");
    let get_desc_field_w: Symbol<'_, GetDescFieldWFn> =
        unsafe { library.get(b"SQLGetDescFieldW\0") }.expect("SQLGetDescFieldW");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();

    // SAFETY: the driver owns whatever it allocates; every handle is freed
    // below (the statement before the connection).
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

        let mut ird: SqlHandle = std::ptr::null_mut();
        assert_eq!(
            get_stmt_attr(
                stmt,
                SQL_ATTR_IMP_ROW_DESC,
                (&mut ird as *mut SqlHandle).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert!(!ird.is_null());

        let mut sql = b"select customer_id, name, country, created_at, credit_limit, active, \
                        rating from customers order by customer_id\0"
            .to_vec();
        assert_eq!(exec_direct(stmt, sql.as_mut_ptr(), -3), SQL_SUCCESS);

        // The NAME field is UTF-16LE and reports bytes: "customer_id" is 11
        // units, so 22 bytes.
        let mut name = [0u16; 128];
        let mut name_length: i32 = 0;
        assert_eq!(
            get_desc_field_w(
                ird,
                1,
                SQL_DESC_NAME,
                name.as_mut_ptr().cast(),
                (name.len() * 2) as i32,
                &mut name_length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(name_length, 22);
        let expected: Vec<u16> = "customer_id".encode_utf16().collect();
        assert_eq!(&name[..expected.len()], expected.as_slice());
        assert_eq!(name[expected.len()], 0);

        // Eight bytes hold three whole units plus the NUL; seven (odd) bytes
        // hold two, and both report the untruncated byte count.
        let mut short = [0u16; 8];
        let mut short_length: i32 = 0;
        assert_eq!(
            get_desc_field_w(
                ird,
                1,
                SQL_DESC_NAME,
                short.as_mut_ptr().cast(),
                8,
                &mut short_length,
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(short_length, 22);
        assert_eq!(&short[..4], &[b'c' as u16, b'u' as u16, b's' as u16, 0]);
        let mut return_code: i16 = -1;
        assert_eq!(
            get_diag_field(
                SQL_HANDLE_STMT,
                stmt,
                0,
                SQL_DIAG_RETURNCODE,
                (&mut return_code as *mut i16).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(return_code, SQL_SUCCESS_WITH_INFO);
        assert_eq!(
            get_desc_field_w(
                ird,
                1,
                SQL_DESC_NAME,
                short.as_mut_ptr().cast(),
                7,
                &mut short_length,
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(short_length, 22);
        assert_eq!(&short[..3], &[b'c' as u16, b'u' as u16, 0]);

        // A null ValuePtr writes no text but reports the byte length.
        assert_eq!(
            get_desc_field_w(
                ird,
                1,
                SQL_DESC_NAME,
                std::ptr::null_mut(),
                256,
                &mut name_length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(name_length, 22);

        // Numeric fields ignore BufferLength. The reference asks the caller to
        // zero the buffer because the field writes only its documented width.
        let mut concise: i32 = 0;
        assert_eq!(
            get_desc_field_w(
                ird,
                1,
                SQL_DESC_CONCISE_TYPE,
                (&mut concise as *mut i32).cast(),
                -1,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(concise, 4);

        // A negative character buffer length is HY090.
        assert_eq!(
            get_desc_field_w(
                ird,
                1,
                SQL_DESC_NAME,
                name.as_mut_ptr().cast(),
                -1,
                &mut name_length,
            ),
            SQL_ERROR
        );
        assert_eq!(
            &diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            b"HY090"
        );

        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

/// `SQLSetDescFieldW` through the real DLL: integer fields keep the value in
/// `ValuePtr` and ignore `BufferLength`, pointer fields keep the address, and a
/// UTF-16LE character field counts `BufferLength` in bytes (a terminator inside
/// the count is trimmed and an odd count floors to whole units). Also covers the
/// `HY090` and invalid-handle errors.
#[test]
fn set_desc_field_w_through_the_dll() {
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
    let get_stmt_attr: Symbol<'_, GetAttrFn> =
        unsafe { library.get(b"SQLGetStmtAttr\0") }.expect("SQLGetStmtAttr");
    let get_desc_field_w: Symbol<'_, GetDescFieldWFn> =
        unsafe { library.get(b"SQLGetDescFieldW\0") }.expect("SQLGetDescFieldW");
    let set_desc_field_w: Symbol<'_, SetDescFieldWFn> =
        unsafe { library.get(b"SQLSetDescFieldW\0") }.expect("SQLSetDescFieldW");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut desc: SqlHandle = std::ptr::null_mut();

    // SAFETY: the driver owns whatever it allocates; every handle is freed
    // below (the statement and descriptor before the connection).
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
        assert_eq!(alloc(SQL_HANDLE_DESC, dbc, &mut desc), SQL_SUCCESS);

        // Header numeric fields: the value is the ValuePtr itself and a
        // negative BufferLength is ignored.
        assert_eq!(
            set_desc_field_w(desc, 0, SQL_DESC_COUNT, 3isize as usize as *mut c_void, -1),
            SQL_SUCCESS
        );
        assert_eq!(
            set_desc_field_w(
                desc,
                0,
                SQL_DESC_ARRAY_SIZE,
                4isize as usize as *mut c_void,
                -1
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            set_desc_field_w(desc, 0, SQL_DESC_BIND_TYPE, std::ptr::null_mut(), 0),
            SQL_SUCCESS
        );

        // Header pointer fields store the address; a null ValuePtr clears it.
        let mut anchor = [0u8; std::mem::size_of::<usize>()];
        assert_eq!(
            set_desc_field_w(
                desc,
                0,
                SQL_DESC_ARRAY_STATUS_PTR,
                anchor.as_mut_ptr().cast(),
                0
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            set_desc_field_w(
                desc,
                0,
                SQL_DESC_BIND_OFFSET_PTR,
                anchor.as_mut_ptr().cast(),
                0
            ),
            SQL_SUCCESS
        );

        let mut count: i16 = 0;
        let mut array_size: usize = 0;
        let mut bind_type: i32 = 0;
        let mut pointer: *mut c_void;
        assert_eq!(
            get_desc_field_w(
                desc,
                0,
                SQL_DESC_COUNT,
                (&mut count as *mut i16).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(count, 3);
        assert_eq!(
            get_desc_field_w(
                desc,
                0,
                SQL_DESC_ARRAY_SIZE,
                (&mut array_size as *mut usize).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(array_size, 4);
        assert_eq!(
            get_desc_field_w(
                desc,
                0,
                SQL_DESC_BIND_TYPE,
                (&mut bind_type as *mut i32).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(bind_type, 0);
        for field in [SQL_DESC_ARRAY_STATUS_PTR, SQL_DESC_BIND_OFFSET_PTR] {
            pointer = std::ptr::null_mut();
            assert_eq!(
                get_desc_field_w(
                    desc,
                    0,
                    field,
                    (&mut pointer as *mut *mut c_void).cast(),
                    0,
                    std::ptr::null_mut(),
                ),
                SQL_SUCCESS
            );
            assert!(!pointer.is_null(), "field {field} should be set");
        }

        assert_eq!(
            set_desc_field_w(desc, 0, SQL_DESC_ARRAY_STATUS_PTR, std::ptr::null_mut(), 0),
            SQL_SUCCESS
        );
        pointer = anchor.as_mut_ptr().cast();
        assert_eq!(
            get_desc_field_w(
                desc,
                0,
                SQL_DESC_ARRAY_STATUS_PTR,
                (&mut pointer as *mut *mut c_void).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert!(pointer.is_null());

        // Record fields: CONCISE_TYPE also sets TYPE, OCTET_LENGTH is a
        // SQLULEN, and the data/indicator/octet-length pointers are stored.
        assert_eq!(
            set_desc_field_w(
                desc,
                1,
                SQL_DESC_CONCISE_TYPE,
                1isize as usize as *mut c_void,
                0
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            set_desc_field_w(
                desc,
                1,
                SQL_DESC_OCTET_LENGTH,
                32isize as usize as *mut c_void,
                0
            ),
            SQL_SUCCESS
        );
        for field in [
            SQL_DESC_DATA_PTR,
            SQL_DESC_INDICATOR_PTR,
            SQL_DESC_OCTET_LENGTH_PTR,
        ] {
            assert_eq!(
                set_desc_field_w(desc, 1, field, anchor.as_mut_ptr().cast(), 0),
                SQL_SUCCESS
            );
        }
        let mut concise: i16 = 0;
        let mut type_code: i16 = 0;
        let mut octet_length: usize = 0;
        assert_eq!(
            get_desc_field_w(
                desc,
                1,
                SQL_DESC_CONCISE_TYPE,
                (&mut concise as *mut i16).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(concise, 1);
        assert_eq!(
            get_desc_field_w(
                desc,
                1,
                SQL_DESC_TYPE,
                (&mut type_code as *mut i16).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(type_code, 1);
        assert_eq!(
            get_desc_field_w(
                desc,
                1,
                SQL_DESC_OCTET_LENGTH,
                (&mut octet_length as *mut usize).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(octet_length, 32);
        for field in [
            SQL_DESC_DATA_PTR,
            SQL_DESC_INDICATOR_PTR,
            SQL_DESC_OCTET_LENGTH_PTR,
        ] {
            pointer = std::ptr::null_mut();
            assert_eq!(
                get_desc_field_w(
                    desc,
                    1,
                    field,
                    (&mut pointer as *mut *mut c_void).cast(),
                    0,
                    std::ptr::null_mut(),
                ),
                SQL_SUCCESS
            );
            assert!(!pointer.is_null(), "field {field} should be set");
        }

        // The IPD NAME is the writable character field. `BufferLength` counts
        // UTF-16LE bytes; a terminator inside the count is trimmed and an odd
        // count floors to whole units.
        let mut ipd: SqlHandle = std::ptr::null_mut();
        assert_eq!(
            get_stmt_attr(
                stmt,
                SQL_ATTR_IMP_PARAM_DESC,
                (&mut ipd as *mut SqlHandle).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert!(!ipd.is_null());
        let mut name = [0u16; 32];
        let read_name = |ipd: SqlHandle, buffer: &mut [u16]| {
            let mut length: i32 = 0;
            // SAFETY: the descriptor handle is live and the buffer is writable
            // for the byte count.
            let return_code = get_desc_field_w(
                ipd,
                1,
                SQL_DESC_NAME,
                buffer.as_mut_ptr().cast(),
                (buffer.len() * 2) as i32,
                &mut length,
            );
            (return_code, length)
        };

        let mut cafe: Vec<u16> = "café".encode_utf16().collect();
        cafe.push(0);
        assert_eq!(
            set_desc_field_w(ipd, 1, SQL_DESC_NAME, cafe.as_mut_ptr().cast(), 8),
            SQL_SUCCESS
        );
        assert_eq!(read_name(ipd, &mut name), (SQL_SUCCESS, 8));
        let expected: Vec<u16> = "café".encode_utf16().collect();
        assert_eq!(&name[..expected.len()], expected.as_slice());

        let mut ab: Vec<u16> = "ab".encode_utf16().collect();
        ab.push(0);
        assert_eq!(
            set_desc_field_w(ipd, 1, SQL_DESC_NAME, ab.as_mut_ptr().cast(), 6),
            SQL_SUCCESS
        );
        assert_eq!(read_name(ipd, &mut name), (SQL_SUCCESS, 4));
        assert_eq!(&name[..2], &[b'a' as u16, b'b' as u16]);

        let mut param: Vec<u16> = "param".encode_utf16().collect();
        param.push(0);
        assert_eq!(
            set_desc_field_w(ipd, 1, SQL_DESC_NAME, param.as_mut_ptr().cast(), 7),
            SQL_SUCCESS
        );
        assert_eq!(read_name(ipd, &mut name), (SQL_SUCCESS, 6));
        assert_eq!(&name[..3], &[b'p' as u16, b'a' as u16, b'r' as u16]);

        // A negative character length other than SQL_NTS is HY090.
        assert_eq!(
            set_desc_field_w(ipd, 1, SQL_DESC_NAME, param.as_mut_ptr().cast(), -1),
            SQL_ERROR
        );
        assert_eq!(
            &diagnostic_state(*get_diag_rec, SQL_HANDLE_DESC, ipd),
            b"HY090"
        );

        // A null descriptor token is SQL_INVALID_HANDLE.
        assert_eq!(
            set_desc_field_w(
                std::ptr::null_mut(),
                0,
                SQL_DESC_COUNT,
                1isize as usize as *mut c_void,
                0
            ),
            SQL_INVALID_HANDLE
        );
        let mut name_length: i32 = 0;
        assert_eq!(
            get_desc_field_w(
                ipd,
                1,
                SQL_DESC_NAME,
                name.as_mut_ptr().cast(),
                64,
                &mut name_length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(name_length, 6);

        assert_eq!(free(SQL_HANDLE_DESC, desc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

/// The ANSI IPD `SQL_DESC_NAME` identifier-length rule through the real DLL:
/// the declared `SQL_MAX_IDENTIFIER_LEN` is 128 bytes, an explicit
/// `BufferLength` above it is `22001` before the text is read, `SQL_NTS` is
/// exempt, and field validity (`HY091`, `HY016`, `07009`) outranks the rule.
#[test]
fn set_desc_field_identifier_length_through_the_dll() {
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
    let get_stmt_attr: Symbol<'_, GetAttrFn> =
        unsafe { library.get(b"SQLGetStmtAttr\0") }.expect("SQLGetStmtAttr");
    let get_desc_field: Symbol<'_, GetDescFieldFn> =
        unsafe { library.get(b"SQLGetDescField\0") }.expect("SQLGetDescField");
    let set_desc_field: Symbol<'_, SetDescFieldFn> =
        unsafe { library.get(b"SQLSetDescField\0") }.expect("SQLSetDescField");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();

    // SAFETY: the driver owns whatever it allocates; every handle is freed
    // below (the statement before the connection).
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

        let mut ard: SqlHandle = std::ptr::null_mut();
        let mut apd: SqlHandle = std::ptr::null_mut();
        let mut ird: SqlHandle = std::ptr::null_mut();
        let mut ipd: SqlHandle = std::ptr::null_mut();
        for (attribute, slot) in [
            (SQL_ATTR_APP_ROW_DESC, &mut ard as *mut SqlHandle),
            (SQL_ATTR_APP_PARAM_DESC, &mut apd as *mut SqlHandle),
            (SQL_ATTR_IMP_ROW_DESC, &mut ird as *mut SqlHandle),
            (SQL_ATTR_IMP_PARAM_DESC, &mut ipd as *mut SqlHandle),
        ] {
            assert_eq!(
                get_stmt_attr(stmt, attribute, slot.cast(), 0, std::ptr::null_mut()),
                SQL_SUCCESS
            );
            assert!(!(*slot).is_null(), "attribute {attribute} handle");
        }

        let read_name = |handle: SqlHandle, buffer: &mut [u8]| {
            let mut length: i32 = 0;
            // SAFETY: the descriptor handle is live and the buffer is writable
            // for its byte length.
            let return_code = get_desc_field(
                handle,
                1,
                SQL_DESC_NAME,
                buffer.as_mut_ptr().cast(),
                buffer.len() as i32,
                &mut length,
            );
            (return_code, length)
        };

        // 127 characters plus the terminator is `BufferLength` 128: accepted,
        // and the terminator is not stored.
        let mut name = vec![b'a'; 127];
        name.push(0);
        assert_eq!(
            set_desc_field(ipd, 1, SQL_DESC_NAME, name.as_mut_ptr().cast(), 128),
            SQL_SUCCESS
        );
        let mut name_out = [0u8; 256];
        assert_eq!(read_name(ipd, &mut name_out), (SQL_SUCCESS, 127));
        assert_eq!(&name_out[..127], vec![b'a'; 127].as_slice());

        // 128 characters plus the terminator is `BufferLength` 129: over the
        // declared limit, `22001` before the text is read.
        let mut over = vec![b'b'; 128];
        over.push(0);
        assert_eq!(
            set_desc_field(ipd, 1, SQL_DESC_NAME, over.as_mut_ptr().cast(), 129),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DESC, ipd),
            *b"22001"
        );

        // `SQL_NTS` is exempt: a 200-byte name NUL-terminates and is accepted.
        let mut long = vec![b'c'; 200];
        long.push(0);
        assert_eq!(
            set_desc_field(
                ipd,
                1,
                SQL_DESC_NAME,
                long.as_mut_ptr().cast(),
                -3 // SQL_NTS
            ),
            SQL_SUCCESS
        );
        assert_eq!(read_name(ipd, &mut name_out), (SQL_SUCCESS, 200));

        // A negative explicit length other than SQL_NTS is HY090.
        assert_eq!(
            set_desc_field(ipd, 1, SQL_DESC_NAME, name.as_mut_ptr().cast(), -1),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DESC, ipd),
            *b"HY090"
        );

        // Field validity outranks the length rule.
        for handle in [ard, apd] {
            assert_eq!(
                set_desc_field(handle, 1, SQL_DESC_NAME, over.as_mut_ptr().cast(), 129),
                SQL_ERROR
            );
            assert_eq!(
                diagnostic_state(*get_diag_rec, SQL_HANDLE_DESC, handle),
                *b"HY091"
            );
        }
        assert_eq!(
            set_desc_field(ird, 1, SQL_DESC_NAME, over.as_mut_ptr().cast(), 129),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DESC, ird),
            *b"HY016"
        );
        assert_eq!(
            set_desc_field(ipd, 0, SQL_DESC_NAME, over.as_mut_ptr().cast(), 129),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DESC, ipd),
            *b"07009"
        );
        assert_eq!(
            set_desc_field(ipd, -1, SQL_DESC_NAME, name.as_mut_ptr().cast(), 128),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DESC, ipd),
            *b"07009"
        );

        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

/// The reference-derived `SQL_DESC_DATA_PTR` consistency check through the real
/// DLL: the record's declared type and octet length must be valid and
/// consistent, an IPD write forces the check without storing the pointer, and
/// an IRD write stays `HY016`.
#[test]
fn set_desc_field_data_ptr_check_through_the_dll() {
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
    let get_stmt_attr: Symbol<'_, GetAttrFn> =
        unsafe { library.get(b"SQLGetStmtAttr\0") }.expect("SQLGetStmtAttr");
    let get_desc_field: Symbol<'_, GetDescFieldFn> =
        unsafe { library.get(b"SQLGetDescField\0") }.expect("SQLGetDescField");
    let set_desc_field: Symbol<'_, SetDescFieldFn> =
        unsafe { library.get(b"SQLSetDescField\0") }.expect("SQLSetDescField");
    let set_desc_field_w: Symbol<'_, SetDescFieldWFn> =
        unsafe { library.get(b"SQLSetDescFieldW\0") }.expect("SQLSetDescFieldW");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut desc: SqlHandle = std::ptr::null_mut();
    let mut wide_desc: SqlHandle = std::ptr::null_mut();

    // SAFETY: the driver owns whatever it allocates; every handle is freed
    // below (the descriptors and statement before the connection).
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
        assert_eq!(alloc(SQL_HANDLE_DESC, dbc, &mut desc), SQL_SUCCESS);
        assert_eq!(alloc(SQL_HANDLE_DESC, dbc, &mut wide_desc), SQL_SUCCESS);

        let mut ard: SqlHandle = std::ptr::null_mut();
        let mut apd: SqlHandle = std::ptr::null_mut();
        let mut ird: SqlHandle = std::ptr::null_mut();
        let mut ipd: SqlHandle = std::ptr::null_mut();
        for (attribute, slot) in [
            (SQL_ATTR_APP_ROW_DESC, &mut ard as *mut SqlHandle),
            (SQL_ATTR_APP_PARAM_DESC, &mut apd as *mut SqlHandle),
            (SQL_ATTR_IMP_ROW_DESC, &mut ird as *mut SqlHandle),
            (SQL_ATTR_IMP_PARAM_DESC, &mut ipd as *mut SqlHandle),
        ] {
            assert_eq!(
                get_stmt_attr(stmt, attribute, slot.cast(), 0, std::ptr::null_mut()),
                SQL_SUCCESS
            );
            assert!(!(*slot).is_null(), "attribute {attribute} handle");
        }

        let mut value = [0u8; 32];
        let buffer: *mut c_void = value.as_mut_ptr().cast();
        let set_numeric = |handle: SqlHandle, field: u16, number: isize| {
            set_desc_field(handle, 1, field, number as usize as *mut c_void, 0)
        };
        let set_wide_numeric = |handle: SqlHandle, field: u16, number: isize| {
            set_desc_field_w(handle, 1, field, number as usize as *mut c_void, 0)
        };
        let set_data_ptr =
            |handle: SqlHandle| set_desc_field(handle, 1, SQL_DESC_DATA_PTR, buffer, 0);
        let state = |handle: SqlHandle| diagnostic_state(*get_diag_rec, SQL_HANDLE_DESC, handle);

        // A fresh application record is SQL_C_DEFAULT with no declared length.
        assert_eq!(set_data_ptr(desc), SQL_SUCCESS);

        // A fixed-size C target requires its byte size.
        assert_eq!(
            set_numeric(desc, SQL_DESC_CONCISE_TYPE, isize::from(SQL_C_SLONG)),
            SQL_SUCCESS
        );
        assert_eq!(set_numeric(desc, SQL_DESC_OCTET_LENGTH, 4), SQL_SUCCESS);
        assert_eq!(set_data_ptr(desc), SQL_SUCCESS);
        assert_eq!(set_numeric(desc, SQL_DESC_OCTET_LENGTH, 2), SQL_SUCCESS);
        assert_eq!(set_data_ptr(desc), SQL_ERROR);
        assert_eq!(state(desc), *b"HY021");

        // A character target accepts any non-negative length.
        assert_eq!(
            set_numeric(desc, SQL_DESC_CONCISE_TYPE, isize::from(SQL_C_CHAR)),
            SQL_SUCCESS
        );
        assert_eq!(set_numeric(desc, SQL_DESC_OCTET_LENGTH, 32), SQL_SUCCESS);
        assert_eq!(set_data_ptr(desc), SQL_SUCCESS);
        assert_eq!(set_numeric(desc, SQL_DESC_OCTET_LENGTH, -1), SQL_SUCCESS);
        assert_eq!(set_data_ptr(desc), SQL_ERROR);
        assert_eq!(state(desc), *b"HY021");

        // An unknown C type is inconsistent.
        assert_eq!(set_numeric(desc, SQL_DESC_CONCISE_TYPE, 9999), SQL_SUCCESS);
        assert_eq!(set_numeric(desc, SQL_DESC_OCTET_LENGTH, 4), SQL_SUCCESS);
        assert_eq!(set_data_ptr(desc), SQL_ERROR);
        assert_eq!(state(desc), *b"HY021");

        // The wide pointer write reaches the same check.
        assert_eq!(
            set_wide_numeric(wide_desc, SQL_DESC_CONCISE_TYPE, 9999),
            SQL_SUCCESS
        );
        assert_eq!(
            set_desc_field_w(wide_desc, 1, SQL_DESC_DATA_PTR, buffer, 0),
            SQL_ERROR
        );
        assert_eq!(state(wide_desc), *b"HY021");

        // A consistent IPD record passes; the forced check stores nothing, so
        // the read still reports the field as invalid. An implicit descriptor's
        // read posts its diagnostics on the owning statement.
        assert_eq!(
            set_numeric(ipd, SQL_DESC_CONCISE_TYPE, isize::from(SQL_INTEGER)),
            SQL_SUCCESS
        );
        assert_eq!(set_numeric(ipd, SQL_DESC_OCTET_LENGTH, 4), SQL_SUCCESS);
        assert_eq!(set_data_ptr(ipd), SQL_SUCCESS);
        let mut pointer: *mut c_void = std::ptr::null_mut();
        assert_eq!(
            get_desc_field(
                ipd,
                1,
                SQL_DESC_DATA_PTR,
                (&mut pointer as *mut *mut c_void).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY091"
        );

        // An IRD never runs the check; the write is HY016.
        assert_eq!(set_data_ptr(ird), SQL_ERROR);
        assert_eq!(state(ird), *b"HY016");

        assert_eq!(free(SQL_HANDLE_DESC, wide_desc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DESC, desc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

/// The reference-derived clear-on-type-change rule through the real DLL: a
/// successful write of a type or type-attribute record field after
/// `SQL_DESC_DATA_PTR` clears the effective data pointer and unbinds the
/// record, on every writable descriptor kind and on bookmark record 0.
#[test]
fn set_desc_field_clear_on_type_change_through_the_dll() {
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
    let get_stmt_attr: Symbol<'_, GetAttrFn> =
        unsafe { library.get(b"SQLGetStmtAttr\0") }.expect("SQLGetStmtAttr");
    let get_desc_field: Symbol<'_, GetDescFieldFn> =
        unsafe { library.get(b"SQLGetDescField\0") }.expect("SQLGetDescField");
    let set_desc_field: Symbol<'_, SetDescFieldFn> =
        unsafe { library.get(b"SQLSetDescField\0") }.expect("SQLSetDescField");
    let set_desc_field_w: Symbol<'_, SetDescFieldWFn> =
        unsafe { library.get(b"SQLSetDescFieldW\0") }.expect("SQLSetDescFieldW");
    let bind_col: Symbol<'_, BindColFn> =
        unsafe { library.get(b"SQLBindCol\0") }.expect("SQLBindCol");
    let bind_parameter: Symbol<'_, BindParameterFn> =
        unsafe { library.get(b"SQLBindParameter\0") }.expect("SQLBindParameter");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut desc: SqlHandle = std::ptr::null_mut();

    // SAFETY: the driver owns whatever it allocates; every handle is freed
    // below (the descriptor and statement before the connection).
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
        assert_eq!(alloc(SQL_HANDLE_DESC, dbc, &mut desc), SQL_SUCCESS);

        let mut ard: SqlHandle = std::ptr::null_mut();
        let mut apd: SqlHandle = std::ptr::null_mut();
        let mut ird: SqlHandle = std::ptr::null_mut();
        let mut ipd: SqlHandle = std::ptr::null_mut();
        for (attribute, slot) in [
            (SQL_ATTR_APP_ROW_DESC, &mut ard as *mut SqlHandle),
            (SQL_ATTR_APP_PARAM_DESC, &mut apd as *mut SqlHandle),
            (SQL_ATTR_IMP_ROW_DESC, &mut ird as *mut SqlHandle),
            (SQL_ATTR_IMP_PARAM_DESC, &mut ipd as *mut SqlHandle),
        ] {
            assert_eq!(
                get_stmt_attr(stmt, attribute, slot.cast(), 0, std::ptr::null_mut()),
                SQL_SUCCESS
            );
            assert!(!(*slot).is_null(), "attribute {attribute} handle");
        }

        let mut data = [0u8; 8];
        let mut indicator: isize = 0;
        let mut octet_length: isize = 0;
        let data_ptr = data.as_mut_ptr().cast::<c_void>();
        let indicator_ptr = &mut indicator as *mut isize;
        let octet_length_ptr = &mut octet_length as *mut isize;

        let set_numeric = |handle: SqlHandle, rec: i16, field: u16, value: isize| {
            set_desc_field(handle, rec, field, descriptor_integer(value), 0)
        };
        let set_pointer = |handle: SqlHandle, rec: i16, field: u16, value: *mut c_void| {
            set_desc_field(handle, rec, field, value, 0)
        };
        let pointer = |handle: SqlHandle, rec: i16, field: u16| -> (SqlReturn, bool) {
            let mut value: *mut c_void = std::ptr::null_mut();
            let code = get_desc_field(
                handle,
                rec,
                field,
                (&mut value as *mut *mut c_void).cast(),
                0,
                std::ptr::null_mut(),
            );
            (code, !value.is_null())
        };
        let numeric = |handle: SqlHandle, rec: i16, field: u16| -> (SqlReturn, isize) {
            let mut value: isize = 0;
            let code = get_desc_field(
                handle,
                rec,
                field,
                (&mut value as *mut isize).cast(),
                0,
                std::ptr::null_mut(),
            );
            (code, value)
        };
        let state = |handle: SqlHandle| diagnostic_state(*get_diag_rec, SQL_HANDLE_DESC, handle);

        // Every trigger field clears an explicit record's data pointer.
        let triggers = [
            (SQL_DESC_TYPE, isize::from(SQL_C_SLONG)),
            (SQL_DESC_CONCISE_TYPE, isize::from(SQL_C_SLONG)),
            (
                SQL_DESC_DATETIME_INTERVAL_CODE,
                isize::from(SQL_CODE_TIMESTAMP),
            ),
            (SQL_DESC_OCTET_LENGTH, 4),
            (SQL_DESC_PRECISION, 10),
            (SQL_DESC_SCALE, 2),
            (SQL_DESC_LENGTH, 12),
            (SQL_DESC_NUM_PREC_RADIX, 10),
        ];
        for (field, value) in triggers {
            let mut fresh: SqlHandle = std::ptr::null_mut();
            assert_eq!(alloc(SQL_HANDLE_DESC, dbc, &mut fresh), SQL_SUCCESS);
            assert_eq!(
                set_pointer(fresh, 1, SQL_DESC_DATA_PTR, data_ptr),
                SQL_SUCCESS,
                "set DATA_PTR before trigger {field}"
            );
            assert_eq!(
                set_numeric(fresh, 1, field, value),
                SQL_SUCCESS,
                "trigger field {field}"
            );
            assert_eq!(
                pointer(fresh, 1, SQL_DESC_DATA_PTR),
                (SQL_SUCCESS, false),
                "trigger field {field} clears DATA_PTR"
            );
            assert_eq!(free(SQL_HANDLE_DESC, fresh), SQL_SUCCESS);
        }

        // An ARD record bound with SQLBindCol becomes the host's indicator-only
        // binding: the data pointer is cleared, the indicator and octet-length
        // pointers remain.
        assert_eq!(
            bind_col(stmt, 1, SQL_C_SLONG, data_ptr, 0, indicator_ptr),
            SQL_SUCCESS
        );
        assert_eq!(
            set_numeric(ard, 1, SQL_DESC_CONCISE_TYPE, isize::from(SQL_C_SLONG)),
            SQL_SUCCESS
        );
        assert_eq!(pointer(ard, 1, SQL_DESC_DATA_PTR), (SQL_SUCCESS, false));
        assert_eq!(pointer(ard, 1, SQL_DESC_INDICATOR_PTR), (SQL_SUCCESS, true));
        assert_eq!(
            pointer(ard, 1, SQL_DESC_OCTET_LENGTH_PTR),
            (SQL_SUCCESS, true)
        );

        // An explicit record with a data pointer and no indicator/octet-length
        // pointers becomes fully unbound.
        assert_eq!(
            set_pointer(desc, 1, SQL_DESC_DATA_PTR, data_ptr),
            SQL_SUCCESS
        );
        assert_eq!(set_numeric(desc, 1, SQL_DESC_OCTET_LENGTH, 4), SQL_SUCCESS);
        assert_eq!(pointer(desc, 1, SQL_DESC_DATA_PTR), (SQL_SUCCESS, false));
        assert_eq!(
            pointer(desc, 1, SQL_DESC_INDICATOR_PTR),
            (SQL_SUCCESS, false)
        );
        assert_eq!(
            pointer(desc, 1, SQL_DESC_OCTET_LENGTH_PTR),
            (SQL_SUCCESS, false)
        );

        // An APD record bound with SQLBindParameter has its effective data
        // pointer cleared.
        assert_eq!(
            bind_parameter(
                stmt,
                1,
                SQL_PARAM_INPUT,
                SQL_C_SLONG,
                SQL_INTEGER,
                0,
                0,
                data_ptr,
                0,
                indicator_ptr,
            ),
            SQL_SUCCESS
        );
        assert_eq!(set_numeric(apd, 1, SQL_DESC_PRECISION, 10), SQL_SUCCESS);
        assert_eq!(pointer(apd, 1, SQL_DESC_DATA_PTR), (SQL_SUCCESS, false));

        // Bookmark record 0 of the ARD: the data pointer is cleared and the
        // indicator/octet-length pointers are not affected.
        assert_eq!(
            set_pointer(ard, 0, SQL_DESC_DATA_PTR, data_ptr),
            SQL_SUCCESS
        );
        assert_eq!(
            set_pointer(ard, 0, SQL_DESC_INDICATOR_PTR, indicator_ptr.cast()),
            SQL_SUCCESS
        );
        assert_eq!(
            set_pointer(ard, 0, SQL_DESC_OCTET_LENGTH_PTR, octet_length_ptr.cast(),),
            SQL_SUCCESS
        );
        assert_eq!(
            set_numeric(ard, 0, SQL_DESC_CONCISE_TYPE, isize::from(SQL_C_SLONG)),
            SQL_SUCCESS
        );
        assert_eq!(pointer(ard, 0, SQL_DESC_DATA_PTR), (SQL_SUCCESS, false));
        assert_eq!(pointer(ard, 0, SQL_DESC_INDICATOR_PTR), (SQL_SUCCESS, true));
        assert_eq!(
            pointer(ard, 0, SQL_DESC_OCTET_LENGTH_PTR),
            (SQL_SUCCESS, true)
        );

        // Bookmark record 0 of an explicit descriptor.
        assert_eq!(
            set_pointer(desc, 0, SQL_DESC_DATA_PTR, data_ptr),
            SQL_SUCCESS
        );
        assert_eq!(set_numeric(desc, 0, SQL_DESC_SCALE, 2), SQL_SUCCESS);
        assert_eq!(pointer(desc, 0, SQL_DESC_DATA_PTR), (SQL_SUCCESS, false));

        // An IPD never stores SQL_DESC_DATA_PTR: the trigger write succeeds
        // and the read stays HY091.
        assert_eq!(
            set_numeric(ipd, 1, SQL_DESC_CONCISE_TYPE, isize::from(SQL_INTEGER)),
            SQL_SUCCESS
        );
        assert_eq!(pointer(ipd, 1, SQL_DESC_DATA_PTR), (SQL_ERROR, false));
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY091"
        );

        // Non-trigger pointer fields do not clear the data pointer.
        assert_eq!(
            set_pointer(ard, 1, SQL_DESC_DATA_PTR, data_ptr),
            SQL_SUCCESS
        );
        assert_eq!(
            set_pointer(ard, 1, SQL_DESC_INDICATOR_PTR, indicator_ptr.cast()),
            SQL_SUCCESS
        );
        assert_eq!(
            set_pointer(ard, 1, SQL_DESC_OCTET_LENGTH_PTR, octet_length_ptr.cast(),),
            SQL_SUCCESS
        );
        assert_eq!(pointer(ard, 1, SQL_DESC_DATA_PTR), (SQL_SUCCESS, true));

        // The IPD-only non-trigger fields do not clear anything either.
        assert_eq!(
            set_numeric(
                ipd,
                1,
                SQL_DESC_PARAMETER_TYPE,
                isize::from(SQL_PARAM_INPUT),
            ),
            SQL_SUCCESS
        );
        assert_eq!(set_numeric(ipd, 1, SQL_DESC_UNNAMED, 1), SQL_SUCCESS);
        let mut name = b"param\0".to_vec();
        assert_eq!(
            set_desc_field(ipd, 1, SQL_DESC_NAME, name.as_mut_ptr().cast(), 6),
            SQL_SUCCESS
        );
        assert_eq!(pointer(ipd, 1, SQL_DESC_DATA_PTR), (SQL_ERROR, false));
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY091"
        );

        // Other fields are not affected by the clear.
        let mut other: SqlHandle = std::ptr::null_mut();
        assert_eq!(alloc(SQL_HANDLE_DESC, dbc, &mut other), SQL_SUCCESS);
        assert_eq!(
            set_pointer(other, 1, SQL_DESC_DATA_PTR, data_ptr),
            SQL_SUCCESS
        );
        assert_eq!(
            set_pointer(other, 1, SQL_DESC_INDICATOR_PTR, indicator_ptr.cast()),
            SQL_SUCCESS
        );
        assert_eq!(
            set_pointer(other, 1, SQL_DESC_OCTET_LENGTH_PTR, octet_length_ptr.cast(),),
            SQL_SUCCESS
        );
        assert_eq!(set_numeric(other, 1, SQL_DESC_PRECISION, 10), SQL_SUCCESS);
        assert_eq!(set_numeric(other, 1, SQL_DESC_SCALE, 2), SQL_SUCCESS);
        assert_eq!(pointer(other, 1, SQL_DESC_DATA_PTR), (SQL_SUCCESS, false));
        assert_eq!(
            pointer(other, 1, SQL_DESC_INDICATOR_PTR),
            (SQL_SUCCESS, true)
        );
        assert_eq!(
            pointer(other, 1, SQL_DESC_OCTET_LENGTH_PTR),
            (SQL_SUCCESS, true)
        );
        assert_eq!(numeric(other, 1, SQL_DESC_PRECISION), (SQL_SUCCESS, 10));
        assert_eq!(free(SQL_HANDLE_DESC, other), SQL_SUCCESS);

        // A trigger write when SQL_DESC_DATA_PTR is already null is a no-op.
        let mut already_null: SqlHandle = std::ptr::null_mut();
        assert_eq!(alloc(SQL_HANDLE_DESC, dbc, &mut already_null), SQL_SUCCESS);
        assert_eq!(
            set_numeric(
                already_null,
                1,
                SQL_DESC_CONCISE_TYPE,
                isize::from(SQL_C_SLONG),
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            pointer(already_null, 1, SQL_DESC_DATA_PTR),
            (SQL_SUCCESS, false)
        );
        assert_eq!(free(SQL_HANDLE_DESC, already_null), SQL_SUCCESS);

        // A failed trigger write leaves the record undefined; no clear is
        // asserted after the failure.
        let mut failed: SqlHandle = std::ptr::null_mut();
        assert_eq!(alloc(SQL_HANDLE_DESC, dbc, &mut failed), SQL_SUCCESS);
        assert_eq!(
            set_pointer(failed, 1, SQL_DESC_DATA_PTR, data_ptr),
            SQL_SUCCESS
        );
        assert_eq!(
            set_numeric(failed, 1, SQL_DESC_TYPE, isize::from(SQL_TYPE_DATE)),
            SQL_ERROR
        );
        assert_eq!(state(failed), *b"HY021");
        assert_eq!(free(SQL_HANDLE_DESC, failed), SQL_SUCCESS);

        // The wide entrypoint shares the set path.
        let mut wide: SqlHandle = std::ptr::null_mut();
        assert_eq!(alloc(SQL_HANDLE_DESC, dbc, &mut wide), SQL_SUCCESS);
        assert_eq!(
            set_pointer(wide, 1, SQL_DESC_DATA_PTR, data_ptr),
            SQL_SUCCESS
        );
        assert_eq!(
            set_desc_field_w(
                wide,
                1,
                SQL_DESC_CONCISE_TYPE,
                descriptor_integer(isize::from(SQL_C_SLONG)),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(pointer(wide, 1, SQL_DESC_DATA_PTR), (SQL_SUCCESS, false));
        assert_eq!(free(SQL_HANDLE_DESC, wide), SQL_SUCCESS);

        assert_eq!(free(SQL_HANDLE_DESC, desc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

/// C target types through the real DLL: the conversion matrix, fixed
/// `BufferLength` being ignored, NULL, truncation, range errors, and invalid
/// targets.
#[test]
fn get_data_c_targets_through_the_dll() {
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
    let fetch: Symbol<'_, FetchFn> = unsafe { library.get(b"SQLFetch\0") }.expect("SQLFetch");
    let get_data: Symbol<'_, GetDataFn> =
        unsafe { library.get(b"SQLGetData\0") }.expect("SQLGetData");

    let customer = b"select customer_id from customers order by customer_id\0";
    let decimal = b"select credit_limit from customers order by customer_id\0";
    let rating = b"select rating from customers order by customer_id\0";
    let active = b"select active from customers order by customer_id\0";
    let country = b"select country from customers order by customer_id\0";
    let created_at = b"select created_at from customers order by customer_id\0";
    let nullable = b"select cast(null as int) as nullable_value\0";
    let binary = b"select cast(0x0001ff as varbinary(3)) as bin_value\0";
    let guid =
        b"select cast('6f9619ff-8b86-d011-b42d-00c04fc964ff' as uniqueidentifier) as guid_value\0";
    let num_text = b"select cast('1234.56' as varchar(20)) as num_text\0";
    let bad_num_text = b"select cast('12x' as varchar(20)) as num_text\0";
    let date_text = b"select cast('2023-01-15' as varchar(20)) as date_text\0";
    let time_text = b"select cast('10:30:00' as varchar(20)) as time_text\0";
    let interval = b"select 'INTERVAL ''63'' YEAR' as c1, 'INTERVAL ''11'' MONTH' as c2, 'INTERVAL ''63'' DAY' as c3, 'INTERVAL ''12'' HOUR' as c4, 'INTERVAL ''39'' MINUTE' as c5, 'INTERVAL ''59.163'' SECOND(3)' as c6, 'INTERVAL ''63-11'' YEAR TO MONTH' as c7, 'INTERVAL ''63 12'' DAY TO HOUR' as c8, 'INTERVAL ''63 12:39'' DAY TO MINUTE' as c9, 'INTERVAL ''63 12:39:59.163'' DAY TO SECOND(3)' as c10, 'INTERVAL ''12:39'' HOUR TO MINUTE' as c11, 'INTERVAL ''12:39:59.163'' HOUR TO SECOND(3)' as c12, 'INTERVAL ''39:59.163'' MINUTE TO SECOND(3)' as c13\0";

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut value = [0u8; 16];
    let mut big = [0u8; 40];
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

        // SQL_INTEGER -> fixed targets ignore BufferLength and report the C
        // type size. The column is then consumed.
        positioned(*exec_direct, *fetch, stmt, customer);
        assert_eq!(
            get_data(
                stmt,
                1,
                SQL_C_SLONG,
                value.as_mut_ptr().cast(),
                0,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!(indicator, 4);
        assert_eq!(&value[..4], &1_i32.to_le_bytes());
        assert_eq!(
            get_data(
                stmt,
                1,
                SQL_C_SLONG,
                value.as_mut_ptr().cast(),
                0,
                &mut indicator,
            ),
            SQL_NO_DATA
        );

        // SQL_INTEGER -> SQL_C_WCHAR is UTF-16LE with a byte indicator.
        positioned(*exec_direct, *fetch, stmt, customer);
        assert_eq!(
            get_data(
                stmt,
                1,
                SQL_C_WCHAR,
                value.as_mut_ptr().cast(),
                64,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!((indicator, &value[..4]), (2, &[b'1', 0, 0, 0][..]));

        // SQL_DECIMAL -> double.
        positioned(*exec_direct, *fetch, stmt, decimal);
        assert_eq!(
            get_data(
                stmt,
                1,
                SQL_C_DOUBLE,
                value.as_mut_ptr().cast(),
                0,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!((indicator, &value[..8]), (8, &5000.0_f64.to_le_bytes()[..]));

        // SQL_FLOAT -> integer truncates the fraction with 01S07.
        positioned(*exec_direct, *fetch, stmt, rating);
        assert_eq!(
            get_data(
                stmt,
                1,
                SQL_C_SLONG,
                value.as_mut_ptr().cast(),
                0,
                &mut indicator,
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(
            &diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            b"01S07"
        );
        assert_eq!((indicator, &value[..4]), (4, &4_i32.to_le_bytes()[..]));

        // SQL_FLOAT -> character with no room for the whole part is 22003.
        positioned(*exec_direct, *fetch, stmt, rating);
        assert_eq!(
            get_data(
                stmt,
                1,
                SQL_C_CHAR,
                value.as_mut_ptr().cast(),
                1,
                &mut indicator,
            ),
            SQL_ERROR
        );
        assert_eq!(
            &diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            b"22003"
        );

        // SQL_BIT -> SQL_C_BIT.
        positioned(*exec_direct, *fetch, stmt, active);
        assert_eq!(
            get_data(
                stmt,
                1,
                SQL_C_BIT,
                value.as_mut_ptr().cast(),
                0,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!((indicator, value[0]), (1, 1));

        // SQL_VARCHAR -> SQL_C_WCHAR.
        positioned(*exec_direct, *fetch, stmt, country);
        assert_eq!(
            get_data(
                stmt,
                1,
                SQL_C_WCHAR,
                value.as_mut_ptr().cast(),
                64,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!((indicator, &value[..6]), (4, &[b'U', 0, b'S', 0, 0, 0][..]));

        // SQL_TYPE_TIMESTAMP -> struct, date (01S07), and an undefined numeric
        // conversion (07006).
        positioned(*exec_direct, *fetch, stmt, created_at);
        assert_eq!(
            get_data(
                stmt,
                1,
                SQL_C_TYPE_TIMESTAMP,
                value.as_mut_ptr().cast(),
                0,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!(indicator, 16);
        assert_eq!(
            &value[..16],
            &[
                0xe7, 0x07, 0x01, 0x00, 0x0f, 0x00, 0x0a, 0x00, 0x1e, 0x00, 0, 0, 0, 0, 0, 0
            ]
        );

        positioned(*exec_direct, *fetch, stmt, created_at);
        assert_eq!(
            get_data(
                stmt,
                1,
                SQL_C_TYPE_DATE,
                value.as_mut_ptr().cast(),
                0,
                &mut indicator,
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(
            &diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            b"01S07"
        );
        assert_eq!(
            (indicator, &value[..6]),
            (6, &[0xe7, 0x07, 0x01, 0x00, 0x0f, 0x00][..])
        );

        positioned(*exec_direct, *fetch, stmt, created_at);
        assert_eq!(
            get_data(
                stmt,
                1,
                SQL_C_SLONG,
                value.as_mut_ptr().cast(),
                0,
                &mut indicator,
            ),
            SQL_ERROR
        );
        assert_eq!(
            &diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            b"07006"
        );

        // NULL integer cells set SQL_NULL_DATA for fixed and character targets.
        positioned(*exec_direct, *fetch, stmt, nullable);
        assert_eq!(
            get_data(
                stmt,
                1,
                SQL_C_SLONG,
                value.as_mut_ptr().cast(),
                0,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!(indicator, SQL_NULL_DATA);
        positioned(*exec_direct, *fetch, stmt, nullable);
        assert_eq!(
            get_data(
                stmt,
                1,
                SQL_C_WCHAR,
                value.as_mut_ptr().cast(),
                64,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!(indicator, SQL_NULL_DATA);

        // An unknown C identifier is HY003; SQL_C_DEFAULT resolves from the
        // column's concise SQL type (INTEGER -> SLONG).
        positioned(*exec_direct, *fetch, stmt, customer);
        assert_eq!(
            get_data(stmt, 1, 9999, value.as_mut_ptr().cast(), 64, &mut indicator,),
            SQL_ERROR
        );
        assert_eq!(
            &diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            b"HY003"
        );
        positioned(*exec_direct, *fetch, stmt, customer);
        assert_eq!(
            get_data(
                stmt,
                1,
                SQL_C_DEFAULT,
                value.as_mut_ptr().cast(),
                64,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!((indicator, &value[..4]), (4, &1_i32.to_le_bytes()[..]));

        // SQL_DECIMAL -> SQL_NUMERIC_STRUCT.
        positioned(*exec_direct, *fetch, stmt, decimal);
        assert_eq!(
            get_data(
                stmt,
                1,
                SQL_C_NUMERIC,
                big.as_mut_ptr().cast(),
                0,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!(indicator, 19);
        assert_eq!(
            &big[..19],
            &[
                0x26, 0x00, 0x01, 0x88, 0x13, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0
            ][..]
        );

        // SQL_BINARY part reads and character rendering.
        positioned(*exec_direct, *fetch, stmt, binary);
        assert_eq!(
            get_data(
                stmt,
                1,
                SQL_C_BINARY,
                big.as_mut_ptr().cast(),
                2,
                &mut indicator,
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(
            &diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            b"01004"
        );
        assert_eq!((indicator, &big[..2]), (3, &[0x00, 0x01][..]));
        assert_eq!(
            get_data(
                stmt,
                1,
                SQL_C_BINARY,
                big.as_mut_ptr().cast(),
                8,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!((indicator, &big[..1]), (1, &[0xff][..]));
        positioned(*exec_direct, *fetch, stmt, binary);
        assert_eq!(
            get_data(
                stmt,
                1,
                SQL_C_CHAR,
                big.as_mut_ptr().cast(),
                64,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!((indicator, &big[..6]), (6, &b"0001FF"[..]));

        // SQL_GUID -> SQLGUID and character text.
        positioned(*exec_direct, *fetch, stmt, guid);
        assert_eq!(
            get_data(
                stmt,
                1,
                SQL_C_GUID,
                value.as_mut_ptr().cast(),
                0,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!(indicator, 16);
        assert_eq!(
            &value[..16],
            &[
                0xff, 0x19, 0x96, 0x6f, 0x86, 0x8b, 0x11, 0xd0, 0xb4, 0x2d, 0x00, 0xc0, 0x4f, 0xc9,
                0x64, 0xff
            ][..]
        );
        positioned(*exec_direct, *fetch, stmt, guid);
        assert_eq!(
            get_data(
                stmt,
                1,
                SQL_C_CHAR,
                big.as_mut_ptr().cast(),
                64,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            (indicator, &big[..36]),
            (36, &b"6F9619FF-8B86-D011-B42D-00C04FC964FF"[..])
        );

        // Character numeric and temporal text parse into the typed targets.
        positioned(*exec_direct, *fetch, stmt, num_text);
        assert_eq!(
            get_data(
                stmt,
                1,
                SQL_C_SLONG,
                value.as_mut_ptr().cast(),
                0,
                &mut indicator,
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(
            &diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            b"01S07"
        );
        assert_eq!((indicator, &value[..4]), (4, &1234_i32.to_le_bytes()[..]));
        positioned(*exec_direct, *fetch, stmt, bad_num_text);
        assert_eq!(
            get_data(
                stmt,
                1,
                SQL_C_SLONG,
                value.as_mut_ptr().cast(),
                0,
                &mut indicator,
            ),
            SQL_ERROR
        );
        assert_eq!(
            &diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            b"22018"
        );
        positioned(*exec_direct, *fetch, stmt, date_text);
        assert_eq!(
            get_data(
                stmt,
                1,
                SQL_C_TYPE_DATE,
                value.as_mut_ptr().cast(),
                0,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            (indicator, &value[..6]),
            (6, &[0xe7, 0x07, 0x01, 0x00, 0x0f, 0x00][..])
        );
        positioned(*exec_direct, *fetch, stmt, time_text);
        assert_eq!(
            get_data(
                stmt,
                1,
                SQL_C_TYPE_TIME,
                value.as_mut_ptr().cast(),
                0,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            (indicator, &value[..6]),
            (6, &[0x0a, 0x00, 0x1e, 0x00, 0x00, 0x00][..])
        );

        // Interval text -> SQL_INTERVAL_STRUCT.
        positioned(*exec_direct, *fetch, stmt, interval);
        assert_eq!(
            get_data(
                stmt,
                1,
                SQL_C_INTERVAL_YEAR,
                big.as_mut_ptr().cast(),
                0,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!(indicator, 28);
        assert_eq!(
            &big[..28],
            &[
                0x01, 0x00, 0x00, 0x00, 0, 0, 0, 0, 0x3f, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0
            ][..]
        );

        // SQLDisconnect invalidates live statement handles, so free the
        // statement first.
        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

/// `SQL_C_WCHAR` part reads hold a split surrogate pair for the next call:
/// `"ab😀cd"` in an 8-byte buffer copies `ab` first, then `😀c`, then `d`.
#[test]
fn get_data_wchar_pair_part_read() {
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
    let exec_direct_w: Symbol<'_, ExecDirectWFn> =
        unsafe { library.get(b"SQLExecDirectW\0") }.expect("SQLExecDirectW");
    let fetch: Symbol<'_, FetchFn> = unsafe { library.get(b"SQLFetch\0") }.expect("SQLFetch");
    let get_data: Symbol<'_, GetDataFn> =
        unsafe { library.get(b"SQLGetData\0") }.expect("SQLGetData");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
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
        // The wide entrypoint carries the non-BMP literal without CP_ACP loss.
        let mut wide: Vec<u16> = "select 'ab😀cd' as pair_text".encode_utf16().collect();
        wide.push(0);
        assert_eq!(exec_direct_w(stmt, wide.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(fetch(stmt), SQL_SUCCESS);

        // Call 1: three units fit, but the third is the high surrogate.
        let mut data = [0xFFu8; 8];
        assert_eq!(
            get_data(
                stmt,
                1,
                SQL_C_WCHAR,
                data.as_mut_ptr().cast(),
                8,
                &mut indicator,
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(
            &diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            b"01004"
        );
        assert_eq!(indicator, 12);
        assert_eq!(&data, &[0x61, 0x00, 0x62, 0x00, 0x00, 0x00, 0xFF, 0xFF]);

        // Call 2: the held pair plus the next unit fill the buffer.
        let mut data = [0xFFu8; 8];
        assert_eq!(
            get_data(
                stmt,
                1,
                SQL_C_WCHAR,
                data.as_mut_ptr().cast(),
                8,
                &mut indicator,
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(
            &diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            b"01004"
        );
        assert_eq!(indicator, 8);
        assert_eq!(&data, &[0x3D, 0xD8, 0x00, 0xDE, 0x63, 0x00, 0x00, 0x00]);

        // Call 3: only the final unit remains.
        let mut data = [0xFFu8; 8];
        assert_eq!(
            get_data(
                stmt,
                1,
                SQL_C_WCHAR,
                data.as_mut_ptr().cast(),
                8,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            diagnostic_return(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            SQL_NO_DATA
        );
        assert_eq!(indicator, 2);
        assert_eq!(&data[..4], &[0x64, 0x00, 0x00, 0x00]);
        assert_eq!(&data[4..], &[0xFF, 0xFF, 0xFF, 0xFF]);

        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

/// A whole surrogate pair that exactly fits the `SQL_C_WCHAR` capacity succeeds
/// without a truncation warning.
#[test]
fn get_data_wchar_pair_exact_fit() {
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
    let exec_direct_w: Symbol<'_, ExecDirectWFn> =
        unsafe { library.get(b"SQLExecDirectW\0") }.expect("SQLExecDirectW");
    let fetch: Symbol<'_, FetchFn> = unsafe { library.get(b"SQLFetch\0") }.expect("SQLFetch");
    let get_data: Symbol<'_, GetDataFn> =
        unsafe { library.get(b"SQLGetData\0") }.expect("SQLGetData");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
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
        let mut wide: Vec<u16> = "select '😀' as pair_text".encode_utf16().collect();
        wide.push(0);
        assert_eq!(exec_direct_w(stmt, wide.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(fetch(stmt), SQL_SUCCESS);

        let mut data = [0xFFu8; 6];
        assert_eq!(
            get_data(
                stmt,
                1,
                SQL_C_WCHAR,
                data.as_mut_ptr().cast(),
                6,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            diagnostic_return(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            SQL_NO_DATA
        );
        assert_eq!(indicator, 4);
        assert_eq!(&data, &[0x3D, 0xD8, 0x00, 0xDE, 0x00, 0x00]);

        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

/// A `SQL_C_WCHAR` buffer with room for only one unit copies no data, writes
/// just the terminator, reports the remaining length, and a later larger buffer
/// completes the pair.
#[test]
fn get_data_wchar_pair_insufficient_buffer() {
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
    let exec_direct_w: Symbol<'_, ExecDirectWFn> =
        unsafe { library.get(b"SQLExecDirectW\0") }.expect("SQLExecDirectW");
    let fetch: Symbol<'_, FetchFn> = unsafe { library.get(b"SQLFetch\0") }.expect("SQLFetch");
    let get_data: Symbol<'_, GetDataFn> =
        unsafe { library.get(b"SQLGetData\0") }.expect("SQLGetData");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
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
        let mut wide: Vec<u16> = "select '😀' as pair_text".encode_utf16().collect();
        wide.push(0);
        assert_eq!(exec_direct_w(stmt, wide.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(fetch(stmt), SQL_SUCCESS);

        // Call 1: one unit of capacity cannot hold the pair.
        let mut data = [0xFFu8; 4];
        assert_eq!(
            get_data(
                stmt,
                1,
                SQL_C_WCHAR,
                data.as_mut_ptr().cast(),
                4,
                &mut indicator,
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(
            &diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            b"01004"
        );
        assert_eq!(indicator, 4);
        assert_eq!(&data, &[0x00, 0x00, 0xFF, 0xFF]);

        // Call 2: a larger buffer completes the pair.
        let mut data = [0xFFu8; 6];
        assert_eq!(
            get_data(
                stmt,
                1,
                SQL_C_WCHAR,
                data.as_mut_ptr().cast(),
                6,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            diagnostic_return(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            SQL_NO_DATA
        );
        assert_eq!(indicator, 4);
        assert_eq!(&data, &[0x3D, 0xD8, 0x00, 0xDE, 0x00, 0x00]);

        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

/// `SQL_ATTR_USE_BOOKMARKS` = `SQL_UB_VARIABLE`; only `SQL_UB_ON` is shared
/// with the other ABI tests.
const SQL_UB_VARIABLE: usize = 2;

/// `SQLDescribeCol(0)` and `SQLNumResultCols` through the real DLL: the virtual
/// IRD bookmark record follows the bookmark mode and is not a result column.
#[test]
fn describe_col_bookmark_record_through_the_dll() {
    with_mock(|library| {
        // SAFETY: symbols resolved with the signatures the driver exports.
        let alloc: Symbol<'_, AllocHandleFn> =
            unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
        let free: Symbol<'_, FreeHandleFn> =
            unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
        let set_env_attr: Symbol<'_, SetEnvAttrFn> =
            unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
        let driver_connect: Symbol<'_, DriverConnectFn> =
            unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
        let exec_direct: Symbol<'_, ExecDirectFn> =
            unsafe { library.get(b"SQLExecDirect\0") }.expect("SQLExecDirect");
        let describe_col: Symbol<'_, DescribeColFn> =
            unsafe { library.get(b"SQLDescribeCol\0") }.expect("SQLDescribeCol");
        let num_result_cols: Symbol<'_, NumResultColsFn> =
            unsafe { library.get(b"SQLNumResultCols\0") }.expect("SQLNumResultCols");
        let set_stmt_attr: Symbol<'_, SetAttrFn> =
            unsafe { library.get(b"SQLSetStmtAttr\0") }.expect("SQLSetStmtAttr");

        let mut env: SqlHandle = std::ptr::null_mut();
        let mut dbc: SqlHandle = std::ptr::null_mut();
        let mut variable: SqlHandle = std::ptr::null_mut();
        let mut fixed: SqlHandle = std::ptr::null_mut();
        let mut name = [0xFFu8; 32];
        let mut name_length: i16 = -1;
        let mut data_type: i16 = 0;
        let mut column_size: usize = 0;
        let mut decimal_digits: i16 = -1;
        let mut nullable: i16 = -1;
        let mut count: i16 = -1;

        // SAFETY: the driver owns whatever it allocates; the handles are freed
        // below (the statements before the connection).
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

            for (statement, bookmarks) in
                [(&mut variable, SQL_UB_VARIABLE), (&mut fixed, SQL_UB_ON)]
            {
                assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut *statement), SQL_SUCCESS);
                assert_eq!(
                    set_stmt_attr(
                        *statement,
                        SQL_ATTR_CURSOR_TYPE,
                        SQL_CURSOR_STATIC as *mut c_void,
                        0,
                    ),
                    SQL_SUCCESS
                );
                assert_eq!(
                    set_stmt_attr(
                        *statement,
                        SQL_ATTR_USE_BOOKMARKS,
                        bookmarks as *mut c_void,
                        0,
                    ),
                    SQL_SUCCESS
                );
                let mut query =
                    b"select customer_id from customers order by customer_id\0".to_vec();
                assert_eq!(exec_direct(*statement, query.as_mut_ptr(), -3), SQL_SUCCESS);

                // The bookmark record never changes the result-column count.
                assert_eq!(num_result_cols(*statement, &mut count), SQL_SUCCESS);
                assert_eq!(count, 1);

                assert_eq!(
                    describe_col(
                        *statement,
                        0,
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
                let (expected_type, expected_size) = if bookmarks == SQL_UB_VARIABLE {
                    (-2, 8)
                } else {
                    (4, 10)
                };
                assert_eq!(name_length, 0);
                assert_eq!(name[0], 0);
                assert_eq!(data_type, expected_type);
                assert_eq!(column_size, expected_size);
                assert_eq!(decimal_digits, 0);
                assert_eq!(nullable, 1);

                // The mock keeps one active cursor per connection, so release
                // this statement before the next mode executes.
                assert_eq!(free(SQL_HANDLE_STMT, *statement), SQL_SUCCESS);
            }

            assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
        }
    });
}

/// `SQLColAttribute(0)` through the real DLL: the mode-shaped `SQL_DESC_TYPE`
/// and `SQL_DESC_OCTET_LENGTH`, and an unchanged `SQL_DESC_COUNT`.
#[test]
fn col_attribute_bookmark_record_through_the_dll() {
    with_mock(|library| {
        // SAFETY: symbols resolved with the signatures the driver exports.
        let alloc: Symbol<'_, AllocHandleFn> =
            unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
        let free: Symbol<'_, FreeHandleFn> =
            unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
        let set_env_attr: Symbol<'_, SetEnvAttrFn> =
            unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
        let driver_connect: Symbol<'_, DriverConnectFn> =
            unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
        let exec_direct: Symbol<'_, ExecDirectFn> =
            unsafe { library.get(b"SQLExecDirect\0") }.expect("SQLExecDirect");
        let col_attribute: Symbol<'_, ColAttributeFn> =
            unsafe { library.get(b"SQLColAttribute\0") }.expect("SQLColAttribute");
        let set_stmt_attr: Symbol<'_, SetAttrFn> =
            unsafe { library.get(b"SQLSetStmtAttr\0") }.expect("SQLSetStmtAttr");

        let mut env: SqlHandle = std::ptr::null_mut();
        let mut dbc: SqlHandle = std::ptr::null_mut();
        let mut variable: SqlHandle = std::ptr::null_mut();
        let mut fixed: SqlHandle = std::ptr::null_mut();

        // SAFETY: the driver owns whatever it allocates; the handles are freed
        // below.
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

            let numeric = |statement: SqlHandle, field: u16| -> (SqlReturn, isize) {
                let mut value: isize = isize::MIN;
                let code = col_attribute(
                    statement,
                    0,
                    field,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    &mut value,
                );
                (code, value)
            };

            for (statement, bookmarks) in
                [(&mut variable, SQL_UB_VARIABLE), (&mut fixed, SQL_UB_ON)]
            {
                assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut *statement), SQL_SUCCESS);
                assert_eq!(
                    set_stmt_attr(
                        *statement,
                        SQL_ATTR_CURSOR_TYPE,
                        SQL_CURSOR_STATIC as *mut c_void,
                        0,
                    ),
                    SQL_SUCCESS
                );
                assert_eq!(
                    set_stmt_attr(
                        *statement,
                        SQL_ATTR_USE_BOOKMARKS,
                        bookmarks as *mut c_void,
                        0,
                    ),
                    SQL_SUCCESS
                );
                let mut query =
                    b"select customer_id from customers order by customer_id\0".to_vec();
                assert_eq!(exec_direct(*statement, query.as_mut_ptr(), -3), SQL_SUCCESS);

                let expected_type = if bookmarks == SQL_UB_VARIABLE { -2 } else { 4 };
                let expected_length = if bookmarks == SQL_UB_VARIABLE { 8 } else { 4 };
                assert_eq!(
                    numeric(*statement, SQL_DESC_TYPE),
                    (SQL_SUCCESS, expected_type)
                );
                assert_eq!(
                    numeric(*statement, SQL_DESC_OCTET_LENGTH),
                    (SQL_SUCCESS, expected_length)
                );
                // The header ignores ColumnNumber and excludes the bookmark.
                assert_eq!(numeric(*statement, SQL_DESC_COUNT), (SQL_SUCCESS, 1));

                // The mock keeps one active cursor per connection, so release
                // this statement before the next mode executes.
                assert_eq!(free(SQL_HANDLE_STMT, *statement), SQL_SUCCESS);
            }

            assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
        }
    });
}

/// `SQLGetDescField`/`SQLGetDescRec(IRD, 0)` and the ARD bookmark record through
/// the real DLL: the frozen IRD shape and the `SQLBindCol(0)` binding.
#[test]
fn get_desc_bookmark_record_through_the_dll() {
    with_mock(|library| {
        // SAFETY: symbols resolved with the signatures the driver exports.
        let alloc: Symbol<'_, AllocHandleFn> =
            unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
        let free: Symbol<'_, FreeHandleFn> =
            unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
        let set_env_attr: Symbol<'_, SetEnvAttrFn> =
            unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
        let driver_connect: Symbol<'_, DriverConnectFn> =
            unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
        let exec_direct: Symbol<'_, ExecDirectFn> =
            unsafe { library.get(b"SQLExecDirect\0") }.expect("SQLExecDirect");
        let set_stmt_attr: Symbol<'_, SetAttrFn> =
            unsafe { library.get(b"SQLSetStmtAttr\0") }.expect("SQLSetStmtAttr");
        let get_stmt_attr: Symbol<'_, GetAttrFn> =
            unsafe { library.get(b"SQLGetStmtAttr\0") }.expect("SQLGetStmtAttr");
        let bind_col: Symbol<'_, BindColFn> =
            unsafe { library.get(b"SQLBindCol\0") }.expect("SQLBindCol");
        let get_desc_field: Symbol<'_, GetDescFieldFn> =
            unsafe { library.get(b"SQLGetDescField\0") }.expect("SQLGetDescField");
        let get_desc_rec: Symbol<'_, GetDescRecFn> =
            unsafe { library.get(b"SQLGetDescRec\0") }.expect("SQLGetDescRec");

        let mut env: SqlHandle = std::ptr::null_mut();
        let mut dbc: SqlHandle = std::ptr::null_mut();
        let mut stmt: SqlHandle = std::ptr::null_mut();

        // SAFETY: the driver owns whatever it allocates; the handles are freed
        // below.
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
                    SQL_ATTR_CURSOR_TYPE,
                    SQL_CURSOR_STATIC as *mut c_void,
                    0,
                ),
                SQL_SUCCESS
            );
            assert_eq!(
                set_stmt_attr(
                    stmt,
                    SQL_ATTR_USE_BOOKMARKS,
                    SQL_UB_VARIABLE as *mut c_void,
                    0,
                ),
                SQL_SUCCESS
            );
            let mut query = b"select customer_id from customers order by customer_id\0".to_vec();
            assert_eq!(exec_direct(stmt, query.as_mut_ptr(), -3), SQL_SUCCESS);

            let mut ird: SqlHandle = std::ptr::null_mut();
            let mut ard: SqlHandle = std::ptr::null_mut();
            assert_eq!(
                get_stmt_attr(
                    stmt,
                    SQL_ATTR_IMP_ROW_DESC,
                    (&mut ird as *mut SqlHandle).cast(),
                    0,
                    std::ptr::null_mut(),
                ),
                SQL_SUCCESS
            );
            assert_eq!(
                get_stmt_attr(
                    stmt,
                    SQL_ATTR_APP_ROW_DESC,
                    (&mut ard as *mut SqlHandle).cast(),
                    0,
                    std::ptr::null_mut(),
                ),
                SQL_SUCCESS
            );

            let small = |desc: SqlHandle, field: u16| -> (SqlReturn, i16) {
                let mut value: i16 = i16::MIN;
                let code = get_desc_field(
                    desc,
                    0,
                    field,
                    (&mut value as *mut i16).cast(),
                    0,
                    std::ptr::null_mut(),
                );
                (code, value)
            };
            let length = |desc: SqlHandle, field: u16| -> (SqlReturn, isize) {
                let mut value: isize = isize::MIN;
                let code = get_desc_field(
                    desc,
                    0,
                    field,
                    (&mut value as *mut isize).cast(),
                    0,
                    std::ptr::null_mut(),
                );
                (code, value)
            };
            let pointer = |desc: SqlHandle, field: u16| -> (SqlReturn, *mut c_void) {
                let mut value: *mut c_void = std::ptr::null_mut();
                let code = get_desc_field(
                    desc,
                    0,
                    field,
                    (&mut value as *mut *mut c_void).cast(),
                    0,
                    std::ptr::null_mut(),
                );
                (code, value)
            };

            // The variable IRD record reports the frozen shape.
            assert_eq!(small(ird, SQL_DESC_TYPE), (SQL_SUCCESS, -2));
            assert_eq!(small(ird, SQL_DESC_CONCISE_TYPE), (SQL_SUCCESS, -2));
            assert_eq!(length(ird, SQL_DESC_OCTET_LENGTH), (SQL_SUCCESS, 8));
            assert_eq!(small(ird, SQL_DESC_PRECISION), (SQL_SUCCESS, 0));
            assert_eq!(small(ird, SQL_DESC_SCALE), (SQL_SUCCESS, 0));
            assert_eq!(small(ird, SQL_DESC_NULLABLE), (SQL_SUCCESS, 1));
            assert_eq!(small(ird, SQL_DESC_UNNAMED), (SQL_SUCCESS, 1));

            let mut name = [0xFFu8; 32];
            let mut name_length: i16 = -1;
            let mut data_type: i16 = 0;
            let mut sub_type: i16 = -1;
            let mut record_length: isize = -1;
            let mut precision: i16 = -1;
            let mut scale: i16 = -1;
            let mut nullable: i16 = -1;
            assert_eq!(
                get_desc_rec(
                    ird,
                    0,
                    name.as_mut_ptr(),
                    name.len() as i16,
                    &mut name_length,
                    &mut data_type,
                    &mut sub_type,
                    &mut record_length,
                    &mut precision,
                    &mut scale,
                    &mut nullable,
                ),
                SQL_SUCCESS
            );
            assert_eq!(data_type, -2);
            assert_eq!(sub_type, 0);
            assert_eq!(record_length, 8);
            assert_eq!(precision, 0);
            assert_eq!(scale, 0);
            assert_eq!(nullable, 1);
            assert_eq!(name_length, 0);
            assert_eq!(name[0], 0);

            // SQLBindCol(0) exposes the buffer and one length/indicator address.
            let mut data = [0u8; 8];
            let mut indicator: isize = 0;
            assert_eq!(
                bind_col(
                    stmt,
                    0,
                    SQL_C_BINARY,
                    data.as_mut_ptr().cast(),
                    8,
                    &mut indicator,
                ),
                SQL_SUCCESS
            );
            assert_eq!(small(ard, SQL_DESC_TYPE), (SQL_SUCCESS, -2));
            assert_eq!(small(ard, SQL_DESC_CONCISE_TYPE), (SQL_SUCCESS, -2));
            assert_eq!(length(ard, SQL_DESC_OCTET_LENGTH), (SQL_SUCCESS, 8));
            let (code, data_pointer) = pointer(ard, SQL_DESC_DATA_PTR);
            assert_eq!(code, SQL_SUCCESS);
            assert!(data_pointer == data.as_mut_ptr().cast::<c_void>());
            let (code, indicator_pointer) = pointer(ard, SQL_DESC_INDICATOR_PTR);
            assert_eq!(code, SQL_SUCCESS);
            assert!(indicator_pointer == (&mut indicator as *mut isize).cast::<c_void>());
            let (code, octet_length_pointer) = pointer(ard, SQL_DESC_OCTET_LENGTH_PTR);
            assert_eq!(code, SQL_SUCCESS);
            assert!(octet_length_pointer == indicator_pointer);

            assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
        }
    });
}

/// `SQLFreeStmt(SQL_UNBIND)` through the real DLL: the ordinary column
/// bindings are cleared and `SQL_DESC_COUNT` returns to 0, while the ARD
/// bookmark record and its binding survive and the next fetch still writes the
/// bound bookmark.
#[test]
fn free_stmt_unbind_keeps_the_bookmark_binding_through_the_dll() {
    with_mock(|library| {
        // SAFETY: symbols resolved with the signatures the driver exports.
        let alloc: Symbol<'_, AllocHandleFn> =
            unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
        let free: Symbol<'_, FreeHandleFn> =
            unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
        let set_env_attr: Symbol<'_, SetEnvAttrFn> =
            unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
        let driver_connect: Symbol<'_, DriverConnectFn> =
            unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
        let exec_direct: Symbol<'_, ExecDirectFn> =
            unsafe { library.get(b"SQLExecDirect\0") }.expect("SQLExecDirect");
        let set_stmt_attr: Symbol<'_, SetAttrFn> =
            unsafe { library.get(b"SQLSetStmtAttr\0") }.expect("SQLSetStmtAttr");
        let get_stmt_attr: Symbol<'_, GetAttrFn> =
            unsafe { library.get(b"SQLGetStmtAttr\0") }.expect("SQLGetStmtAttr");
        let bind_col: Symbol<'_, BindColFn> =
            unsafe { library.get(b"SQLBindCol\0") }.expect("SQLBindCol");
        let free_stmt: Symbol<'_, FreeStmtFn> =
            unsafe { library.get(b"SQLFreeStmt\0") }.expect("SQLFreeStmt");
        let fetch: Symbol<'_, FetchFn> = unsafe { library.get(b"SQLFetch\0") }.expect("SQLFetch");
        let get_desc_field: Symbol<'_, GetDescFieldFn> =
            unsafe { library.get(b"SQLGetDescField\0") }.expect("SQLGetDescField");

        let mut env: SqlHandle = std::ptr::null_mut();
        let mut dbc: SqlHandle = std::ptr::null_mut();
        let mut stmt: SqlHandle = std::ptr::null_mut();

        // SAFETY: the driver owns whatever it allocates; the handles are freed
        // below.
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
                    SQL_ATTR_CURSOR_TYPE,
                    SQL_CURSOR_STATIC as *mut c_void,
                    0,
                ),
                SQL_SUCCESS
            );
            assert_eq!(
                set_stmt_attr(
                    stmt,
                    SQL_ATTR_USE_BOOKMARKS,
                    SQL_UB_VARIABLE as *mut c_void,
                    0,
                ),
                SQL_SUCCESS
            );
            let mut query = b"select customer_id from customers order by customer_id\0".to_vec();
            assert_eq!(exec_direct(stmt, query.as_mut_ptr(), -3), SQL_SUCCESS);

            let mut ard: SqlHandle = std::ptr::null_mut();
            assert_eq!(
                get_stmt_attr(
                    stmt,
                    SQL_ATTR_APP_ROW_DESC,
                    (&mut ard as *mut SqlHandle).cast(),
                    0,
                    std::ptr::null_mut(),
                ),
                SQL_SUCCESS
            );

            let small = |desc: SqlHandle, rec: i16, field: u16| -> (SqlReturn, i16) {
                let mut value: i16 = i16::MIN;
                let code = get_desc_field(
                    desc,
                    rec,
                    field,
                    (&mut value as *mut i16).cast(),
                    0,
                    std::ptr::null_mut(),
                );
                (code, value)
            };
            let length = |desc: SqlHandle, rec: i16, field: u16| -> (SqlReturn, isize) {
                let mut value: isize = isize::MIN;
                let code = get_desc_field(
                    desc,
                    rec,
                    field,
                    (&mut value as *mut isize).cast(),
                    0,
                    std::ptr::null_mut(),
                );
                (code, value)
            };
            let pointer = |desc: SqlHandle, rec: i16, field: u16| -> (SqlReturn, *mut c_void) {
                let mut value: *mut c_void = std::ptr::null_mut();
                let code = get_desc_field(
                    desc,
                    rec,
                    field,
                    (&mut value as *mut *mut c_void).cast(),
                    0,
                    std::ptr::null_mut(),
                );
                (code, value)
            };

            let mut bookmark = [0u8; 8];
            let mut bookmark_indicator: isize = 0;
            let mut data = [0xAAu8; 64];
            let mut indicator: isize = 77;
            assert_eq!(
                bind_col(
                    stmt,
                    0,
                    SQL_C_BINARY,
                    bookmark.as_mut_ptr().cast(),
                    bookmark.len() as isize,
                    &mut bookmark_indicator,
                ),
                SQL_SUCCESS
            );
            assert_eq!(
                bind_col(
                    stmt,
                    1,
                    SQL_C_CHAR,
                    data.as_mut_ptr().cast(),
                    data.len() as isize,
                    &mut indicator,
                ),
                SQL_SUCCESS
            );
            assert_eq!(small(ard, 0, SQL_DESC_COUNT), (SQL_SUCCESS, 1));

            // The first fetch writes both the bookmark and the ordinary column.
            assert_eq!(fetch(stmt), SQL_SUCCESS);
            assert_eq!(bookmark_indicator, 8);
            assert_eq!(u64::from_le_bytes(bookmark), 1);
            assert_eq!(indicator, 1);
            assert_eq!(&data[..2], b"1\0");

            // SQL_UNBIND clears the ordinary binding and resets the count.
            assert_eq!(free_stmt(stmt, SQL_UNBIND), SQL_SUCCESS);
            assert_eq!(small(ard, 0, SQL_DESC_COUNT), (SQL_SUCCESS, 0));
            assert_eq!(pointer(ard, 1, SQL_DESC_DATA_PTR).0, SQL_NO_DATA);

            // The bookmark record and its binding survive.
            assert_eq!(small(ard, 0, SQL_DESC_TYPE), (SQL_SUCCESS, SQL_C_BINARY));
            assert_eq!(
                small(ard, 0, SQL_DESC_CONCISE_TYPE),
                (SQL_SUCCESS, SQL_C_BINARY)
            );
            assert_eq!(length(ard, 0, SQL_DESC_OCTET_LENGTH), (SQL_SUCCESS, 8));
            let (code, data_pointer) = pointer(ard, 0, SQL_DESC_DATA_PTR);
            assert_eq!(code, SQL_SUCCESS);
            assert!(data_pointer == bookmark.as_mut_ptr().cast::<c_void>());
            let (code, indicator_pointer) = pointer(ard, 0, SQL_DESC_INDICATOR_PTR);
            assert_eq!(code, SQL_SUCCESS);
            assert!(indicator_pointer == (&mut bookmark_indicator as *mut isize).cast::<c_void>());
            let (code, octet_length_pointer) = pointer(ard, 0, SQL_DESC_OCTET_LENGTH_PTR);
            assert_eq!(code, SQL_SUCCESS);
            assert!(octet_length_pointer == indicator_pointer);

            // The next fetch still writes the bound bookmark and leaves the
            // unbound ordinary buffers untouched.
            bookmark = [0u8; 8];
            bookmark_indicator = 0;
            data = [0xAAu8; 64];
            indicator = 77;
            assert_eq!(fetch(stmt), SQL_SUCCESS);
            assert_eq!(bookmark_indicator, 8);
            assert_eq!(u64::from_le_bytes(bookmark), 2);
            assert_eq!(indicator, 77);
            assert_eq!(data, [0xAAu8; 64]);

            assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
        }
    });
}

/// `SQLSetDescField`/`SQLSetDescRec(ARD, 0)` through the real DLL: independent
/// pointer fields, the unbind, the explicit-descriptor exemption, and the
/// APD/IPD/IRD gates.
#[test]
fn set_desc_bookmark_record_through_the_dll() {
    with_mock(|library| {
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
        let set_stmt_attr: Symbol<'_, SetAttrFn> =
            unsafe { library.get(b"SQLSetStmtAttr\0") }.expect("SQLSetStmtAttr");
        let get_stmt_attr: Symbol<'_, GetAttrFn> =
            unsafe { library.get(b"SQLGetStmtAttr\0") }.expect("SQLGetStmtAttr");
        let set_desc_field: Symbol<'_, SetDescFieldFn> =
            unsafe { library.get(b"SQLSetDescField\0") }.expect("SQLSetDescField");
        let set_desc_rec: Symbol<'_, SetDescRecFn> =
            unsafe { library.get(b"SQLSetDescRec\0") }.expect("SQLSetDescRec");
        let get_desc_field: Symbol<'_, GetDescFieldFn> =
            unsafe { library.get(b"SQLGetDescField\0") }.expect("SQLGetDescField");

        let mut env: SqlHandle = std::ptr::null_mut();
        let mut dbc: SqlHandle = std::ptr::null_mut();
        let mut stmt: SqlHandle = std::ptr::null_mut();
        let mut explicit: SqlHandle = std::ptr::null_mut();

        // SAFETY: the driver owns whatever it allocates; the handles are freed
        // below (the descriptor and statement before the connection).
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
            assert_eq!(alloc(SQL_HANDLE_DESC, dbc, &mut explicit), SQL_SUCCESS);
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
                set_stmt_attr(
                    stmt,
                    SQL_ATTR_USE_BOOKMARKS,
                    SQL_UB_VARIABLE as *mut c_void,
                    0,
                ),
                SQL_SUCCESS
            );
            let mut query = b"select customer_id from customers order by customer_id\0".to_vec();
            assert_eq!(exec_direct(stmt, query.as_mut_ptr(), -3), SQL_SUCCESS);

            let mut ard: SqlHandle = std::ptr::null_mut();
            let mut apd: SqlHandle = std::ptr::null_mut();
            let mut ird: SqlHandle = std::ptr::null_mut();
            let mut ipd: SqlHandle = std::ptr::null_mut();
            for (attribute, slot) in [
                (SQL_ATTR_APP_ROW_DESC, &mut ard as *mut SqlHandle),
                (SQL_ATTR_APP_PARAM_DESC, &mut apd as *mut SqlHandle),
                (SQL_ATTR_IMP_ROW_DESC, &mut ird as *mut SqlHandle),
                (SQL_ATTR_IMP_PARAM_DESC, &mut ipd as *mut SqlHandle),
            ] {
                assert_eq!(
                    get_stmt_attr(stmt, attribute, slot.cast(), 0, std::ptr::null_mut()),
                    SQL_SUCCESS
                );
            }

            let small = |desc: SqlHandle, field: u16| -> (SqlReturn, i16) {
                let mut value: i16 = i16::MIN;
                let code = get_desc_field(
                    desc,
                    0,
                    field,
                    (&mut value as *mut i16).cast(),
                    0,
                    std::ptr::null_mut(),
                );
                (code, value)
            };
            let length = |desc: SqlHandle, field: u16| -> (SqlReturn, isize) {
                let mut value: isize = isize::MIN;
                let code = get_desc_field(
                    desc,
                    0,
                    field,
                    (&mut value as *mut isize).cast(),
                    0,
                    std::ptr::null_mut(),
                );
                (code, value)
            };
            let pointer = |desc: SqlHandle, field: u16| -> (SqlReturn, *mut c_void) {
                let mut value: *mut c_void = std::ptr::null_mut();
                let code = get_desc_field(
                    desc,
                    0,
                    field,
                    (&mut value as *mut *mut c_void).cast(),
                    0,
                    std::ptr::null_mut(),
                );
                (code, value)
            };

            let mut data = [0u8; 8];
            let mut indicator: isize = 0;
            let data_ptr = data.as_mut_ptr().cast::<c_void>();
            let indicator_ptr = &mut indicator as *mut isize;

            // One SQLSetDescRec writes the type, byte length, and pointers; the
            // null StringLengthPtr leaves OCTET_LENGTH_PTR null while the
            // non-null IndicatorPtr is stored independently.
            assert_eq!(
                set_desc_rec(
                    ard,
                    0,
                    SQL_C_BINARY,
                    0,
                    8,
                    0,
                    0,
                    data_ptr,
                    std::ptr::null_mut(),
                    indicator_ptr,
                ),
                SQL_SUCCESS
            );
            assert_eq!(small(ard, SQL_DESC_TYPE), (SQL_SUCCESS, -2));
            assert_eq!(small(ard, SQL_DESC_CONCISE_TYPE), (SQL_SUCCESS, -2));
            assert_eq!(length(ard, SQL_DESC_OCTET_LENGTH), (SQL_SUCCESS, 8));
            let (code, value) = pointer(ard, SQL_DESC_DATA_PTR);
            assert_eq!(code, SQL_SUCCESS);
            assert!(value == data_ptr);
            let (code, value) = pointer(ard, SQL_DESC_INDICATOR_PTR);
            assert_eq!(code, SQL_SUCCESS);
            assert!(value == indicator_ptr.cast::<c_void>());
            let (code, value) = pointer(ard, SQL_DESC_OCTET_LENGTH_PTR);
            assert_eq!(code, SQL_SUCCESS);
            assert!(value.is_null());

            // SQLSetDescField writes one field; a null DATA_PTR unbinds.
            assert_eq!(
                set_desc_field(ard, 0, SQL_DESC_OCTET_LENGTH, descriptor_integer(8), 0),
                SQL_SUCCESS
            );
            assert_eq!(length(ard, SQL_DESC_OCTET_LENGTH), (SQL_SUCCESS, 8));
            assert_eq!(
                set_desc_field(ard, 0, SQL_DESC_DATA_PTR, std::ptr::null_mut(), 0),
                SQL_SUCCESS
            );
            let (code, value) = pointer(ard, SQL_DESC_DATA_PTR);
            assert_eq!(code, SQL_SUCCESS);
            assert!(value.is_null());

            // An explicitly allocated descriptor accepts record 0.
            assert_eq!(
                set_desc_rec(
                    explicit,
                    0,
                    SQL_C_BINARY,
                    0,
                    8,
                    0,
                    0,
                    data_ptr,
                    std::ptr::null_mut(),
                    indicator_ptr,
                ),
                SQL_SUCCESS
            );
            assert_eq!(small(explicit, SQL_DESC_TYPE), (SQL_SUCCESS, -2));
            assert_eq!(length(explicit, SQL_DESC_OCTET_LENGTH), (SQL_SUCCESS, 8));
            let (code, value) = pointer(explicit, SQL_DESC_DATA_PTR);
            assert_eq!(code, SQL_SUCCESS);
            assert!(value == data_ptr);

            // The implicit APD and IPD reject record 0 with 07009.
            assert_eq!(
                set_desc_field(apd, 0, SQL_DESC_OCTET_LENGTH, descriptor_integer(8), 0),
                SQL_ERROR
            );
            assert_eq!(
                diagnostic_state(*get_diag_rec, SQL_HANDLE_DESC, apd),
                *b"07009"
            );
            assert_eq!(
                set_desc_rec(
                    ipd,
                    0,
                    SQL_C_BINARY,
                    0,
                    8,
                    0,
                    0,
                    data_ptr,
                    std::ptr::null_mut(),
                    indicator_ptr,
                ),
                SQL_ERROR
            );
            assert_eq!(
                diagnostic_state(*get_diag_rec, SQL_HANDLE_DESC, ipd),
                *b"07009"
            );

            // The IRD record is read-only with HY016, and record 0 never
            // changes the result-column count.
            assert_eq!(
                set_desc_field(ird, 0, SQL_DESC_OCTET_LENGTH, descriptor_integer(8), 0),
                SQL_ERROR
            );
            assert_eq!(
                diagnostic_state(*get_diag_rec, SQL_HANDLE_DESC, ird),
                *b"HY016"
            );
            assert_eq!(small(ird, SQL_DESC_COUNT), (SQL_SUCCESS, 1));
            assert_eq!(small(ard, SQL_DESC_COUNT), (SQL_SUCCESS, 0));

            assert_eq!(free(SQL_HANDLE_DESC, explicit), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
        }
    });
}

/// `SQLGetDescRec`/`SQLGetDescRecW` on record 0 (the bookmark record) through
/// the real DLL with a bound column and bookmarks off: the implicit ARD record
/// exists with the default application type, the implicit APD and IPD reject
/// it with 07009, an explicit descriptor accepts it, and the IRD rejects it.
#[test]
fn get_desc_rec_bookmark_record_through_the_dll() {
    with_mock(|library| {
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
        let get_stmt_attr: Symbol<'_, GetAttrFn> =
            unsafe { library.get(b"SQLGetStmtAttr\0") }.expect("SQLGetStmtAttr");
        let bind_col: Symbol<'_, BindColFn> =
            unsafe { library.get(b"SQLBindCol\0") }.expect("SQLBindCol");
        let get_desc_rec: Symbol<'_, GetDescRecFn> =
            unsafe { library.get(b"SQLGetDescRec\0") }.expect("SQLGetDescRec");
        let get_desc_rec_w: Symbol<'_, GetDescRecWFn> =
            unsafe { library.get(b"SQLGetDescRecW\0") }.expect("SQLGetDescRecW");

        let mut env: SqlHandle = std::ptr::null_mut();
        let mut dbc: SqlHandle = std::ptr::null_mut();
        let mut stmt: SqlHandle = std::ptr::null_mut();
        let mut explicit: SqlHandle = std::ptr::null_mut();

        // SAFETY: the driver owns whatever it allocates; the handles are freed
        // below (the descriptor and statement before the connection).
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
            assert_eq!(alloc(SQL_HANDLE_DESC, dbc, &mut explicit), SQL_SUCCESS);

            let mut query = b"select customer_id from customers order by customer_id\0".to_vec();
            assert_eq!(exec_direct(stmt, query.as_mut_ptr(), -3), SQL_SUCCESS);

            // A bound column with bookmarks left at the default OFF.
            let mut value: i32 = 0;
            let mut indicator: isize = 0;
            assert_eq!(
                bind_col(
                    stmt,
                    1,
                    SQL_C_SLONG,
                    (&mut value as *mut i32).cast(),
                    4,
                    &mut indicator,
                ),
                SQL_SUCCESS
            );

            let mut ard: SqlHandle = std::ptr::null_mut();
            let mut apd: SqlHandle = std::ptr::null_mut();
            let mut ird: SqlHandle = std::ptr::null_mut();
            let mut ipd: SqlHandle = std::ptr::null_mut();
            for (attribute, slot) in [
                (SQL_ATTR_APP_ROW_DESC, &mut ard as *mut SqlHandle),
                (SQL_ATTR_APP_PARAM_DESC, &mut apd as *mut SqlHandle),
                (SQL_ATTR_IMP_ROW_DESC, &mut ird as *mut SqlHandle),
                (SQL_ATTR_IMP_PARAM_DESC, &mut ipd as *mut SqlHandle),
            ] {
                assert_eq!(
                    get_stmt_attr(stmt, attribute, slot.cast(), 0, std::ptr::null_mut()),
                    SQL_SUCCESS
                );
            }

            let mut typ: i16 = -1;
            let mut sub: i16 = -1;
            let mut length: isize = -1;
            let mut precision: i16 = -1;
            let mut scale: i16 = -1;
            let mut nullable: i16 = -1;

            // ANSI: implicit ARD record 0 exists with the default application
            // type and no octet length.
            assert_eq!(
                get_desc_rec(
                    ard,
                    0,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    &mut typ,
                    &mut sub,
                    &mut length,
                    &mut precision,
                    &mut scale,
                    &mut nullable,
                ),
                SQL_SUCCESS
            );
            assert_eq!(typ, SQL_C_DEFAULT);
            assert_eq!(length, 0);

            // Implicit APD and IPD reject record 0 with 07009 on the descriptor.
            for desc in [apd, ipd] {
                assert_eq!(
                    get_desc_rec(
                        desc,
                        0,
                        std::ptr::null_mut(),
                        0,
                        std::ptr::null_mut(),
                        std::ptr::null_mut(),
                        std::ptr::null_mut(),
                        std::ptr::null_mut(),
                        std::ptr::null_mut(),
                        std::ptr::null_mut(),
                        std::ptr::null_mut(),
                    ),
                    SQL_ERROR
                );
                assert_eq!(
                    diagnostic_state(*get_diag_rec, SQL_HANDLE_DESC, desc),
                    *b"07009"
                );
            }

            // An explicitly allocated descriptor accepts record 0.
            assert_eq!(
                get_desc_rec(
                    explicit,
                    0,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                ),
                SQL_SUCCESS
            );

            // The IRD rejects record 0 while bookmarks are off.
            assert_eq!(
                get_desc_rec(
                    ird,
                    0,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                ),
                SQL_ERROR
            );
            assert_eq!(
                diagnostic_state(*get_diag_rec, SQL_HANDLE_DESC, ird),
                *b"07009"
            );

            // Wide: the same record-0 contract.
            typ = -1;
            length = -1;
            assert_eq!(
                get_desc_rec_w(
                    ard,
                    0,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    &mut typ,
                    &mut sub,
                    &mut length,
                    &mut precision,
                    &mut scale,
                    &mut nullable,
                ),
                SQL_SUCCESS
            );
            assert_eq!(typ, SQL_C_DEFAULT);
            assert_eq!(length, 0);

            for desc in [apd, ipd] {
                assert_eq!(
                    get_desc_rec_w(
                        desc,
                        0,
                        std::ptr::null_mut(),
                        0,
                        std::ptr::null_mut(),
                        std::ptr::null_mut(),
                        std::ptr::null_mut(),
                        std::ptr::null_mut(),
                        std::ptr::null_mut(),
                        std::ptr::null_mut(),
                        std::ptr::null_mut(),
                    ),
                    SQL_ERROR
                );
                assert_eq!(
                    diagnostic_state(*get_diag_rec, SQL_HANDLE_DESC, desc),
                    *b"07009"
                );
            }

            assert_eq!(
                get_desc_rec_w(
                    explicit,
                    0,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                ),
                SQL_SUCCESS
            );

            assert_eq!(
                get_desc_rec_w(
                    ird,
                    0,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                ),
                SQL_ERROR
            );
            assert_eq!(
                diagnostic_state(*get_diag_rec, SQL_HANDLE_DESC, ird),
                *b"07009"
            );

            assert_eq!(free(SQL_HANDLE_DESC, explicit), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
        }
    });
}

/// The four descriptor read entrypoints the datetime assertions exercise.
struct DescriptorReaders {
    field: GetDescFieldFn,
    field_w: GetDescFieldWFn,
    rec: GetDescRecFn,
    rec_w: GetDescRecWFn,
}

/// Assert the datetime descriptor fields on record 1 through both the ANSI and
/// wide field and record entrypoints.
fn assert_datetime_descriptor_record(
    readers: &DescriptorReaders,
    desc: SqlHandle,
    concise: i16,
    code: i16,
    octet_length: Option<isize>,
    label: &str,
) {
    for (entrypoint, read) in [
        ("SQLGetDescField", readers.field),
        ("SQLGetDescFieldW", readers.field_w),
    ] {
        let mut value: i16 = -1;
        assert_eq!(
            unsafe {
                read(
                    desc,
                    1,
                    SQL_DESC_TYPE,
                    (&mut value as *mut i16).cast(),
                    0,
                    std::ptr::null_mut(),
                )
            },
            SQL_SUCCESS,
            "{label}: {entrypoint} SQL_DESC_TYPE"
        );
        assert_eq!(value, SQL_DATETIME, "{label}: {entrypoint} SQL_DESC_TYPE");

        value = -1;
        assert_eq!(
            unsafe {
                read(
                    desc,
                    1,
                    SQL_DESC_CONCISE_TYPE,
                    (&mut value as *mut i16).cast(),
                    0,
                    std::ptr::null_mut(),
                )
            },
            SQL_SUCCESS,
            "{label}: {entrypoint} SQL_DESC_CONCISE_TYPE"
        );
        assert_eq!(
            value, concise,
            "{label}: {entrypoint} SQL_DESC_CONCISE_TYPE"
        );

        value = -1;
        assert_eq!(
            unsafe {
                read(
                    desc,
                    1,
                    SQL_DESC_DATETIME_INTERVAL_CODE,
                    (&mut value as *mut i16).cast(),
                    0,
                    std::ptr::null_mut(),
                )
            },
            SQL_SUCCESS,
            "{label}: {entrypoint} SQL_DESC_DATETIME_INTERVAL_CODE"
        );
        assert_eq!(
            value, code,
            "{label}: {entrypoint} SQL_DESC_DATETIME_INTERVAL_CODE"
        );

        if let Some(expected) = octet_length {
            let mut length: isize = -1;
            assert_eq!(
                unsafe {
                    read(
                        desc,
                        1,
                        SQL_DESC_OCTET_LENGTH,
                        (&mut length as *mut isize).cast(),
                        0,
                        std::ptr::null_mut(),
                    )
                },
                SQL_SUCCESS,
                "{label}: {entrypoint} SQL_DESC_OCTET_LENGTH"
            );
            assert_eq!(
                length, expected,
                "{label}: {entrypoint} SQL_DESC_OCTET_LENGTH"
            );
        }
    }

    let mut record_type: i16 = -1;
    let mut sub_type: i16 = -1;
    let mut length: isize = -1;
    assert_eq!(
        unsafe {
            (readers.rec)(
                desc,
                1,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                &mut record_type,
                &mut sub_type,
                &mut length,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        },
        SQL_SUCCESS,
        "{label}: SQLGetDescRec"
    );
    assert_eq!(record_type, SQL_DATETIME, "{label}: SQLGetDescRec TypePtr");
    assert_eq!(sub_type, code, "{label}: SQLGetDescRec SubTypePtr");
    if let Some(expected) = octet_length {
        assert_eq!(length, expected, "{label}: SQLGetDescRec LengthPtr");
    }

    let mut record_type_w: i16 = -1;
    let mut sub_type_w: i16 = -1;
    let mut length_w: isize = -1;
    assert_eq!(
        unsafe {
            (readers.rec_w)(
                desc,
                1,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                &mut record_type_w,
                &mut sub_type_w,
                &mut length_w,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        },
        SQL_SUCCESS,
        "{label}: SQLGetDescRecW"
    );
    assert_eq!(
        record_type_w, SQL_DATETIME,
        "{label}: SQLGetDescRecW TypePtr"
    );
    assert_eq!(sub_type_w, code, "{label}: SQLGetDescRecW SubTypePtr");
    if let Some(expected) = octet_length {
        assert_eq!(length_w, expected, "{label}: SQLGetDescRecW LengthPtr");
    }
}

// SQL type identifiers the IPD `ColumnSize`/`DecimalDigits` assertions use
// that `common` does not define.
const SQL_CHAR: i16 = 1;
const SQL_NUMERIC: i16 = 2;
const SQL_DECIMAL: i16 = 3;
const SQL_SMALLINT: i16 = 5;
const SQL_FLOAT: i16 = 6;
const SQL_REAL: i16 = 7;
const SQL_DOUBLE: i16 = 8;
const SQL_LONGVARCHAR: i16 = -1;
const SQL_BINARY: i16 = -2;
const SQL_VARBINARY: i16 = -3;
const SQL_LONGVARBINARY: i16 = -4;
const SQL_BIGINT: i16 = -5;
const SQL_TINYINT: i16 = -6;
const SQL_BIT: i16 = -7;
const SQL_WCHAR: i16 = -8;
const SQL_WVARCHAR: i16 = -9;
const SQL_WLONGVARCHAR: i16 = -10;
const SQL_INTERVAL_YEAR: i16 = 101;
const SQL_INTERVAL_SECOND: i16 = 106;
const SQL_INTERVAL_DAY_TO_SECOND: i16 = 110;
const SQL_INTERVAL_HOUR_TO_SECOND: i16 = 112;
const SQL_INTERVAL_MINUTE_TO_SECOND: i16 = 113;

/// Assert the IPD `SQL_DESC_LENGTH`, `SQL_DESC_PRECISION`, and
/// `SQL_DESC_SCALE` fields through both field entrypoints and the record
/// entrypoints' `PrecisionPtr`/`ScalePtr`.
fn assert_ipd_length_precision_scale(
    readers: &DescriptorReaders,
    ipd: SqlHandle,
    length: isize,
    precision: i16,
    scale: i16,
    label: &str,
) {
    for (entrypoint, read) in [
        ("SQLGetDescField", readers.field),
        ("SQLGetDescFieldW", readers.field_w),
    ] {
        let mut value: isize = -1;
        assert_eq!(
            unsafe {
                read(
                    ipd,
                    1,
                    SQL_DESC_LENGTH,
                    (&mut value as *mut isize).cast(),
                    0,
                    std::ptr::null_mut(),
                )
            },
            SQL_SUCCESS,
            "{label}: {entrypoint} SQL_DESC_LENGTH"
        );
        assert_eq!(value, length, "{label}: {entrypoint} SQL_DESC_LENGTH");

        let mut small: i16 = -1;
        assert_eq!(
            unsafe {
                read(
                    ipd,
                    1,
                    SQL_DESC_PRECISION,
                    (&mut small as *mut i16).cast(),
                    0,
                    std::ptr::null_mut(),
                )
            },
            SQL_SUCCESS,
            "{label}: {entrypoint} SQL_DESC_PRECISION"
        );
        assert_eq!(small, precision, "{label}: {entrypoint} SQL_DESC_PRECISION");

        small = -1;
        assert_eq!(
            unsafe {
                read(
                    ipd,
                    1,
                    SQL_DESC_SCALE,
                    (&mut small as *mut i16).cast(),
                    0,
                    std::ptr::null_mut(),
                )
            },
            SQL_SUCCESS,
            "{label}: {entrypoint} SQL_DESC_SCALE"
        );
        assert_eq!(small, scale, "{label}: {entrypoint} SQL_DESC_SCALE");
    }

    let mut record_precision: i16 = -1;
    let mut record_scale: i16 = -1;
    assert_eq!(
        unsafe {
            (readers.rec)(
                ipd,
                1,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                &mut record_precision,
                &mut record_scale,
                std::ptr::null_mut(),
            )
        },
        SQL_SUCCESS,
        "{label}: SQLGetDescRec"
    );
    assert_eq!(
        record_precision, precision,
        "{label}: SQLGetDescRec PrecisionPtr"
    );
    assert_eq!(record_scale, scale, "{label}: SQLGetDescRec ScalePtr");

    let mut record_precision_w: i16 = -1;
    let mut record_scale_w: i16 = -1;
    assert_eq!(
        unsafe {
            (readers.rec_w)(
                ipd,
                1,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                &mut record_precision_w,
                &mut record_scale_w,
                std::ptr::null_mut(),
            )
        },
        SQL_SUCCESS,
        "{label}: SQLGetDescRecW"
    );
    assert_eq!(
        record_precision_w, precision,
        "{label}: SQLGetDescRecW PrecisionPtr"
    );
    assert_eq!(record_scale_w, scale, "{label}: SQLGetDescRecW ScalePtr");
}

/// Datetime descriptor reporting through the real DLL: `SQLBindParameter` and
/// `SQLBindCol` record a datetime C or SQL type as `SQL_DATETIME` plus the
/// concise type and `SQL_DESC_DATETIME_INTERVAL_CODE` on the APD, ARD, and IPD
/// for both the ODBC 3.x (91/92/93) and 2.x (9/10/11) identifiers, and
/// `SQLGetDescField`/`W` and `SQLGetDescRec`/`W` report the same fields.
///
/// Also covers the reference-derived `SQL_DESC_DATETIME_INTERVAL_CODE`
/// re-derivation through the real DLL: a subcode write re-derives
/// `SQL_DESC_CONCISE_TYPE` for a datetime or interval effective type (explicit
/// concise records and `SQLBindCol`/`SQLBindParameter` binding-derived
/// records), while a non-datetime record keeps its concise type and the
/// verbose `SQL_DESC_TYPE` path is unchanged.
#[test]
fn datetime_descriptor_fields_through_the_dll() {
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
    let bind_parameter: Symbol<'_, BindParameterFn> =
        unsafe { library.get(b"SQLBindParameter\0") }.expect("SQLBindParameter");
    let bind_col: Symbol<'_, BindColFn> =
        unsafe { library.get(b"SQLBindCol\0") }.expect("SQLBindCol");
    let get_stmt_attr: Symbol<'_, GetAttrFn> =
        unsafe { library.get(b"SQLGetStmtAttr\0") }.expect("SQLGetStmtAttr");
    let get_desc_field: Symbol<'_, GetDescFieldFn> =
        unsafe { library.get(b"SQLGetDescField\0") }.expect("SQLGetDescField");
    let get_desc_field_w: Symbol<'_, GetDescFieldWFn> =
        unsafe { library.get(b"SQLGetDescFieldW\0") }.expect("SQLGetDescFieldW");
    let get_desc_rec: Symbol<'_, GetDescRecFn> =
        unsafe { library.get(b"SQLGetDescRec\0") }.expect("SQLGetDescRec");
    let get_desc_rec_w: Symbol<'_, GetDescRecWFn> =
        unsafe { library.get(b"SQLGetDescRecW\0") }.expect("SQLGetDescRecW");
    let set_desc_field: Symbol<'_, SetDescFieldFn> =
        unsafe { library.get(b"SQLSetDescField\0") }.expect("SQLSetDescField");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut desc: SqlHandle = std::ptr::null_mut();

    // SAFETY: the driver owns whatever it allocates; every handle is freed
    // below (the descriptor and statement before the connection).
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
        assert_eq!(alloc(SQL_HANDLE_DESC, dbc, &mut desc), SQL_SUCCESS);

        let mut ard: SqlHandle = std::ptr::null_mut();
        let mut apd: SqlHandle = std::ptr::null_mut();
        let mut ipd: SqlHandle = std::ptr::null_mut();
        for (attribute, slot) in [
            (SQL_ATTR_APP_ROW_DESC, &mut ard as *mut SqlHandle),
            (SQL_ATTR_APP_PARAM_DESC, &mut apd as *mut SqlHandle),
            (SQL_ATTR_IMP_PARAM_DESC, &mut ipd as *mut SqlHandle),
        ] {
            assert_eq!(
                get_stmt_attr(stmt, attribute, slot.cast(), 0, std::ptr::null_mut()),
                SQL_SUCCESS
            );
            assert!(!(*slot).is_null(), "attribute {attribute} handle");
        }

        let mut data = [0u8; 16];
        let mut indicator: isize = 0;
        let readers = DescriptorReaders {
            field: *get_desc_field,
            field_w: *get_desc_field_w,
            rec: *get_desc_rec,
            rec_w: *get_desc_rec_w,
        };

        // APD: ValueType for both identifier families.
        for (value_type, parameter_type, column_size, concise, code, octet_length) in [
            (
                SQL_C_TYPE_DATE,
                SQL_TYPE_DATE,
                10,
                SQL_C_TYPE_DATE,
                SQL_CODE_DATE,
                6,
            ),
            (
                SQL_C_TYPE_TIME,
                SQL_TYPE_TIME,
                8,
                SQL_C_TYPE_TIME,
                SQL_CODE_TIME,
                6,
            ),
            (
                SQL_C_TYPE_TIMESTAMP,
                SQL_TYPE_TIMESTAMP,
                23,
                SQL_C_TYPE_TIMESTAMP,
                SQL_CODE_TIMESTAMP,
                16,
            ),
            (SQL_C_DATE, SQL_TYPE_DATE, 10, SQL_C_DATE, SQL_CODE_DATE, 6),
            (SQL_C_TIME, SQL_TYPE_TIME, 8, SQL_C_TIME, SQL_CODE_TIME, 6),
            (
                SQL_C_TIMESTAMP,
                SQL_TYPE_TIMESTAMP,
                23,
                SQL_C_TIMESTAMP,
                SQL_CODE_TIMESTAMP,
                16,
            ),
        ] {
            assert_eq!(
                bind_parameter(
                    stmt,
                    1,
                    SQL_PARAM_INPUT,
                    value_type,
                    parameter_type,
                    column_size,
                    0,
                    data.as_mut_ptr().cast(),
                    data.len() as isize,
                    &mut indicator,
                ),
                SQL_SUCCESS,
                "bind ValueType {value_type}"
            );
            assert_datetime_descriptor_record(
                &readers,
                apd,
                concise,
                code,
                Some(octet_length),
                &format!("APD ValueType {value_type}"),
            );
        }

        // ARD: TargetType for both identifier families.
        for (target_type, concise, code, octet_length) in [
            (SQL_C_TYPE_DATE, SQL_C_TYPE_DATE, SQL_CODE_DATE, 6),
            (SQL_C_TYPE_TIME, SQL_C_TYPE_TIME, SQL_CODE_TIME, 6),
            (
                SQL_C_TYPE_TIMESTAMP,
                SQL_C_TYPE_TIMESTAMP,
                SQL_CODE_TIMESTAMP,
                16,
            ),
            (SQL_C_DATE, SQL_C_DATE, SQL_CODE_DATE, 6),
            (SQL_C_TIME, SQL_C_TIME, SQL_CODE_TIME, 6),
            (SQL_C_TIMESTAMP, SQL_C_TIMESTAMP, SQL_CODE_TIMESTAMP, 16),
        ] {
            assert_eq!(
                bind_col(
                    stmt,
                    1,
                    target_type,
                    data.as_mut_ptr().cast(),
                    data.len() as isize,
                    &mut indicator,
                ),
                SQL_SUCCESS,
                "bind TargetType {target_type}"
            );
            assert_datetime_descriptor_record(
                &readers,
                ard,
                concise,
                code,
                Some(octet_length),
                &format!("ARD TargetType {target_type}"),
            );
        }

        // IPD: ParameterType for both identifier families, plus the
        // ColumnSize/DecimalDigits mapping to LENGTH/PRECISION/SCALE.
        for (value_type, parameter_type, column_size, decimal_digits, concise, code, precision) in [
            (
                SQL_C_TYPE_DATE,
                SQL_TYPE_DATE,
                10,
                0,
                SQL_TYPE_DATE,
                SQL_CODE_DATE,
                0,
            ),
            (
                SQL_C_TYPE_TIME,
                SQL_TYPE_TIME,
                8,
                3,
                SQL_TYPE_TIME,
                SQL_CODE_TIME,
                3,
            ),
            (
                SQL_C_TYPE_TIMESTAMP,
                SQL_TYPE_TIMESTAMP,
                23,
                3,
                SQL_TYPE_TIMESTAMP,
                SQL_CODE_TIMESTAMP,
                3,
            ),
            (SQL_C_DATE, SQL_DATE, 10, 0, SQL_DATE, SQL_CODE_DATE, 0),
            (SQL_C_TIME, SQL_TIME, 8, 3, SQL_TIME, SQL_CODE_TIME, 3),
            (
                SQL_C_TIMESTAMP,
                SQL_TIMESTAMP,
                23,
                3,
                SQL_TIMESTAMP,
                SQL_CODE_TIMESTAMP,
                3,
            ),
        ] {
            assert_eq!(
                bind_parameter(
                    stmt,
                    1,
                    SQL_PARAM_INPUT,
                    value_type,
                    parameter_type,
                    column_size,
                    decimal_digits,
                    data.as_mut_ptr().cast(),
                    data.len() as isize,
                    &mut indicator,
                ),
                SQL_SUCCESS,
                "bind ParameterType {parameter_type}"
            );
            assert_datetime_descriptor_record(
                &readers,
                ipd,
                concise,
                code,
                None,
                &format!("IPD ParameterType {parameter_type}"),
            );
            assert_ipd_length_precision_scale(
                &readers,
                ipd,
                column_size as isize,
                precision,
                0,
                &format!("IPD ParameterType {parameter_type}"),
            );
        }

        // IPD: ColumnSize/DecimalDigits mapping for character, binary,
        // numeric, interval, and ignored types.
        for (parameter_type, column_size, decimal_digits, length, precision, scale) in [
            (SQL_CHAR, 20, 5, 20, 0, 0),
            (SQL_VARCHAR, 20, 5, 20, 0, 0),
            (SQL_LONGVARCHAR, 20, 5, 20, 0, 0),
            (SQL_WCHAR, 20, 5, 20, 0, 0),
            (SQL_WVARCHAR, 20, 5, 20, 0, 0),
            (SQL_WLONGVARCHAR, 20, 5, 20, 0, 0),
            (SQL_BINARY, 16, 5, 16, 0, 0),
            (SQL_VARBINARY, 16, 5, 16, 0, 0),
            (SQL_LONGVARBINARY, 16, 5, 16, 0, 0),
            (SQL_DECIMAL, 12, 4, 0, 12, 4),
            (SQL_NUMERIC, 12, 4, 0, 12, 4),
            (SQL_FLOAT, 24, 4, 0, 24, 0),
            (SQL_REAL, 24, 4, 0, 24, 0),
            (SQL_DOUBLE, 24, 4, 0, 24, 0),
            (SQL_INTERVAL_YEAR, 10, 4, 10, 0, 0),
            (SQL_INTERVAL_SECOND, 10, 4, 10, 4, 0),
            (SQL_INTERVAL_DAY_TO_SECOND, 10, 4, 10, 4, 0),
            (SQL_INTERVAL_HOUR_TO_SECOND, 10, 4, 10, 4, 0),
            (SQL_INTERVAL_MINUTE_TO_SECOND, 10, 4, 10, 4, 0),
            (SQL_INTEGER, 10, 4, 0, 0, 0),
            (SQL_SMALLINT, 10, 4, 0, 0, 0),
            (SQL_TINYINT, 10, 4, 0, 0, 0),
            (SQL_BIGINT, 10, 4, 0, 0, 0),
            (SQL_BIT, 1, 4, 0, 0, 0),
        ] {
            assert_eq!(
                bind_parameter(
                    stmt,
                    1,
                    SQL_PARAM_INPUT,
                    SQL_C_CHAR,
                    parameter_type,
                    column_size,
                    decimal_digits,
                    data.as_mut_ptr().cast(),
                    data.len() as isize,
                    &mut indicator,
                ),
                SQL_SUCCESS,
                "bind ParameterType {parameter_type}"
            );
            assert_ipd_length_precision_scale(
                &readers,
                ipd,
                length,
                precision,
                scale,
                &format!("IPD ParameterType {parameter_type}"),
            );
        }

        // The reference-derived SQL_DESC_DATETIME_INTERVAL_CODE re-derivation:
        // a subcode write re-derives SQL_DESC_CONCISE_TYPE for a datetime or
        // interval effective type, while a non-datetime record keeps its
        // concise type and the verbose SQL_DESC_TYPE path is unchanged.
        let numeric = |handle: SqlHandle, rec: i16, field: u16| -> (SqlReturn, isize) {
            let mut value: isize = 0;
            let code = get_desc_field(
                handle,
                rec,
                field,
                (&mut value as *mut isize).cast(),
                0,
                std::ptr::null_mut(),
            );
            (code, value)
        };
        let set_numeric = |handle: SqlHandle, rec: i16, field: u16, value: isize| {
            set_desc_field(handle, rec, field, descriptor_integer(value), 0)
        };

        // An explicit concise datetime record: SQL_TYPE_DATE (91) with subcode
        // SQL_CODE_TIME (2) re-derives SQL_TYPE_TIME (92) and reads
        // SQL_DATETIME (9).
        assert_eq!(
            set_numeric(desc, 1, SQL_DESC_CONCISE_TYPE, isize::from(SQL_TYPE_DATE)),
            SQL_SUCCESS
        );
        assert_eq!(
            numeric(desc, 1, SQL_DESC_CONCISE_TYPE),
            (SQL_SUCCESS, isize::from(SQL_TYPE_DATE))
        );
        assert_eq!(
            set_numeric(
                desc,
                1,
                SQL_DESC_DATETIME_INTERVAL_CODE,
                isize::from(SQL_CODE_TIME)
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            numeric(desc, 1, SQL_DESC_CONCISE_TYPE),
            (SQL_SUCCESS, isize::from(SQL_TYPE_TIME))
        );
        assert_eq!(
            numeric(desc, 1, SQL_DESC_TYPE),
            (SQL_SUCCESS, isize::from(SQL_DATETIME))
        );
        assert_eq!(
            numeric(desc, 1, SQL_DESC_DATETIME_INTERVAL_CODE),
            (SQL_SUCCESS, isize::from(SQL_CODE_TIME))
        );

        // An explicit concise interval record: SQL_INTERVAL_YEAR (101) with
        // subcode 2 re-derives SQL_INTERVAL_MONTH (102) and reads SQL_INTERVAL
        // (10).
        const SQL_INTERVAL_MONTH: i16 = 102;
        assert_eq!(
            set_numeric(
                desc,
                2,
                SQL_DESC_CONCISE_TYPE,
                isize::from(SQL_INTERVAL_YEAR)
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            set_numeric(desc, 2, SQL_DESC_DATETIME_INTERVAL_CODE, 2),
            SQL_SUCCESS
        );
        assert_eq!(
            numeric(desc, 2, SQL_DESC_CONCISE_TYPE),
            (SQL_SUCCESS, isize::from(SQL_INTERVAL_MONTH))
        );
        assert_eq!(
            numeric(desc, 2, SQL_DESC_TYPE),
            (SQL_SUCCESS, isize::from(SQL_INTERVAL))
        );
        assert_eq!(
            numeric(desc, 2, SQL_DESC_DATETIME_INTERVAL_CODE),
            (SQL_SUCCESS, 2)
        );

        // A binding-derived datetime effective type re-derives on a subcode
        // write: the ARD binding's C target type.
        assert_eq!(
            bind_col(
                stmt,
                1,
                SQL_C_TYPE_DATE,
                data.as_mut_ptr().cast(),
                data.len() as isize,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            numeric(ard, 1, SQL_DESC_CONCISE_TYPE),
            (SQL_SUCCESS, isize::from(SQL_C_TYPE_DATE))
        );
        assert_eq!(
            set_numeric(
                ard,
                1,
                SQL_DESC_DATETIME_INTERVAL_CODE,
                isize::from(SQL_CODE_TIME)
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            numeric(ard, 1, SQL_DESC_CONCISE_TYPE),
            (SQL_SUCCESS, isize::from(SQL_TYPE_TIME))
        );
        assert_eq!(
            numeric(ard, 1, SQL_DESC_TYPE),
            (SQL_SUCCESS, isize::from(SQL_DATETIME))
        );
        assert_eq!(
            numeric(ard, 1, SQL_DESC_DATETIME_INTERVAL_CODE),
            (SQL_SUCCESS, isize::from(SQL_CODE_TIME))
        );

        // The IPD binding's SQL parameter type.
        assert_eq!(
            bind_parameter(
                stmt,
                1,
                SQL_PARAM_INPUT,
                SQL_C_TYPE_DATE,
                SQL_TYPE_DATE,
                10,
                0,
                data.as_mut_ptr().cast(),
                data.len() as isize,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            numeric(ipd, 1, SQL_DESC_CONCISE_TYPE),
            (SQL_SUCCESS, isize::from(SQL_TYPE_DATE))
        );
        assert_eq!(
            set_numeric(
                ipd,
                1,
                SQL_DESC_DATETIME_INTERVAL_CODE,
                isize::from(SQL_CODE_TIME)
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            numeric(ipd, 1, SQL_DESC_CONCISE_TYPE),
            (SQL_SUCCESS, isize::from(SQL_TYPE_TIME))
        );
        assert_eq!(
            numeric(ipd, 1, SQL_DESC_TYPE),
            (SQL_SUCCESS, isize::from(SQL_DATETIME))
        );
        assert_eq!(
            numeric(ipd, 1, SQL_DESC_DATETIME_INTERVAL_CODE),
            (SQL_SUCCESS, isize::from(SQL_CODE_TIME))
        );

        // An APD binding-derived datetime record: the binding's C value type
        // selects the datetime family and the subcode write re-derives the
        // concise type.
        assert_eq!(
            bind_parameter(
                stmt,
                1,
                SQL_PARAM_INPUT,
                SQL_C_TYPE_DATE,
                SQL_TYPE_DATE,
                10,
                0,
                data.as_mut_ptr().cast(),
                data.len() as isize,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            numeric(apd, 1, SQL_DESC_CONCISE_TYPE),
            (SQL_SUCCESS, isize::from(SQL_C_TYPE_DATE))
        );
        assert_eq!(
            set_numeric(
                apd,
                1,
                SQL_DESC_DATETIME_INTERVAL_CODE,
                isize::from(SQL_CODE_TIME)
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            numeric(apd, 1, SQL_DESC_CONCISE_TYPE),
            (SQL_SUCCESS, isize::from(SQL_TYPE_TIME))
        );
        assert_eq!(
            numeric(apd, 1, SQL_DESC_TYPE),
            (SQL_SUCCESS, isize::from(SQL_DATETIME))
        );
        assert_eq!(
            numeric(apd, 1, SQL_DESC_DATETIME_INTERVAL_CODE),
            (SQL_SUCCESS, isize::from(SQL_CODE_TIME))
        );

        // A binding-derived interval record: the ARD binding's interval C
        // target type selects the interval family and the subcode write
        // re-derives the concise interval type.
        assert_eq!(
            bind_col(
                stmt,
                1,
                SQL_INTERVAL_YEAR,
                data.as_mut_ptr().cast(),
                data.len() as isize,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            numeric(ard, 1, SQL_DESC_CONCISE_TYPE),
            (SQL_SUCCESS, isize::from(SQL_INTERVAL_YEAR))
        );
        assert_eq!(
            set_numeric(ard, 1, SQL_DESC_DATETIME_INTERVAL_CODE, 2),
            SQL_SUCCESS
        );
        assert_eq!(
            numeric(ard, 1, SQL_DESC_CONCISE_TYPE),
            (SQL_SUCCESS, isize::from(SQL_INTERVAL_MONTH))
        );
        assert_eq!(
            numeric(ard, 1, SQL_DESC_TYPE),
            (SQL_SUCCESS, isize::from(SQL_INTERVAL))
        );
        assert_eq!(
            numeric(ard, 1, SQL_DESC_DATETIME_INTERVAL_CODE),
            (SQL_SUCCESS, 2)
        );

        // A non-datetime record keeps its concise type and stores the code
        // override.
        assert_eq!(
            set_numeric(desc, 3, SQL_DESC_CONCISE_TYPE, isize::from(SQL_C_CHAR)),
            SQL_SUCCESS
        );
        assert_eq!(
            set_numeric(
                desc,
                3,
                SQL_DESC_DATETIME_INTERVAL_CODE,
                isize::from(SQL_CODE_TIME)
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            numeric(desc, 3, SQL_DESC_CONCISE_TYPE),
            (SQL_SUCCESS, isize::from(SQL_C_CHAR))
        );
        assert_eq!(
            numeric(desc, 3, SQL_DESC_TYPE),
            (SQL_SUCCESS, isize::from(SQL_C_CHAR))
        );
        assert_eq!(
            numeric(desc, 3, SQL_DESC_DATETIME_INTERVAL_CODE),
            (SQL_SUCCESS, isize::from(SQL_CODE_TIME))
        );

        // The existing verbose SQL_DESC_TYPE path is unchanged: a verbose
        // datetime type derives its concise type from the subcode, and a later
        // subcode write updates it.
        assert_eq!(
            set_numeric(desc, 4, SQL_DESC_TYPE, isize::from(SQL_DATETIME)),
            SQL_SUCCESS
        );
        assert_eq!(
            set_numeric(
                desc,
                4,
                SQL_DESC_DATETIME_INTERVAL_CODE,
                isize::from(SQL_CODE_TIMESTAMP)
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            numeric(desc, 4, SQL_DESC_CONCISE_TYPE),
            (SQL_SUCCESS, isize::from(SQL_TYPE_TIMESTAMP))
        );
        assert_eq!(
            numeric(desc, 4, SQL_DESC_TYPE),
            (SQL_SUCCESS, isize::from(SQL_DATETIME))
        );
        assert_eq!(
            numeric(desc, 4, SQL_DESC_DATETIME_INTERVAL_CODE),
            (SQL_SUCCESS, isize::from(SQL_CODE_TIMESTAMP))
        );

        // The verbose interval path is unchanged too.
        assert_eq!(
            set_numeric(desc, 5, SQL_DESC_TYPE, isize::from(SQL_INTERVAL)),
            SQL_SUCCESS
        );
        assert_eq!(
            set_numeric(desc, 5, SQL_DESC_DATETIME_INTERVAL_CODE, 1),
            SQL_SUCCESS
        );
        assert_eq!(
            numeric(desc, 5, SQL_DESC_CONCISE_TYPE),
            (SQL_SUCCESS, isize::from(SQL_INTERVAL_YEAR))
        );
        assert_eq!(
            numeric(desc, 5, SQL_DESC_TYPE),
            (SQL_SUCCESS, isize::from(SQL_INTERVAL))
        );
        assert_eq!(
            numeric(desc, 5, SQL_DESC_DATETIME_INTERVAL_CODE),
            (SQL_SUCCESS, 1)
        );

        assert_eq!(free(SQL_HANDLE_DESC, desc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

/// `SQLGetDescField`/`W` through the real DLL for the column detail fields:
/// integer fields write only their documented width (`SQLUSMALLINT` for
/// unsigned/searchable/fixed-prec-scale; `SQLUINTEGER` for updatable,
/// case-sensitive, auto-unique, and num-prec-radix — the updatable width is the
/// existing host deviation), and character fields count `BufferLength` in bytes
/// in the wide form.
#[test]
fn column_detail_descriptor_fields_through_the_dll() {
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
    let exec_direct: Symbol<'_, ExecDirectFn> =
        unsafe { library.get(b"SQLExecDirect\0") }.expect("SQLExecDirect");
    let get_stmt_attr: Symbol<'_, GetAttrFn> =
        unsafe { library.get(b"SQLGetStmtAttr\0") }.expect("SQLGetStmtAttr");
    let get_desc_field: Symbol<'_, GetDescFieldFn> =
        unsafe { library.get(b"SQLGetDescField\0") }.expect("SQLGetDescField");
    let get_desc_field_w: Symbol<'_, GetDescFieldWFn> =
        unsafe { library.get(b"SQLGetDescFieldW\0") }.expect("SQLGetDescFieldW");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut ird: SqlHandle = std::ptr::null_mut();

    // SAFETY: the driver owns whatever it allocates; every handle is freed
    // below (the statement before the connection).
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
            get_stmt_attr(
                stmt,
                SQL_ATTR_IMP_ROW_DESC,
                (&mut ird as *mut SqlHandle).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert!(!ird.is_null());

        let mut sql = b"select customer_id, name from customers order by customer_id\0".to_vec();
        assert_eq!(exec_direct(stmt, sql.as_mut_ptr(), -3), SQL_SUCCESS);

        for (field, width, expected) in [
            (SQL_DESC_UNSIGNED, 2, 0),
            (SQL_DESC_SEARCHABLE, 2, 2),
            (SQL_DESC_FIXED_PREC_SCALE, 2, 0),
            (SQL_DESC_UPDATABLE, 4, 2),
            (SQL_DESC_CASE_SENSITIVE, 4, 0),
            (SQL_DESC_AUTO_UNIQUE_VALUE, 4, 0),
            (SQL_DESC_NUM_PREC_RADIX, 4, 10),
        ] {
            for wide_form in [false, true] {
                let mut buffer = [0xAAu8; 8];
                let return_code = if wide_form {
                    get_desc_field_w(
                        ird,
                        1,
                        field,
                        buffer.as_mut_ptr().cast(),
                        0,
                        std::ptr::null_mut(),
                    )
                } else {
                    get_desc_field(
                        ird,
                        1,
                        field,
                        buffer.as_mut_ptr().cast(),
                        0,
                        std::ptr::null_mut(),
                    )
                };
                assert_eq!(return_code, SQL_SUCCESS, "field {field}");
                let value = match width {
                    2 => u16::from_le_bytes([buffer[0], buffer[1]]) as isize,
                    4 => i32::from_le_bytes([buffer[0], buffer[1], buffer[2], buffer[3]]) as isize,
                    _ => unreachable!(),
                };
                assert_eq!(value, expected, "field {field}");
                assert!(
                    buffer[width..].iter().all(|byte| *byte == 0xAA),
                    "field {field} wrote beyond its {width}-byte width"
                );
            }
        }

        // Character fields report byte lengths in the wide form.
        let mut ansi = [0u8; 64];
        let mut ansi_length: i32 = -1;
        assert_eq!(
            get_desc_field(
                ird,
                2,
                SQL_DESC_TYPE_NAME,
                ansi.as_mut_ptr().cast(),
                ansi.len() as i32,
                &mut ansi_length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(ansi_length, 8);
        assert_eq!(&ansi[..9], b"nvarchar\0");
        let mut wide_buffer = [0u16; 64];
        let mut wide_length: i32 = -1;
        assert_eq!(
            get_desc_field_w(
                ird,
                2,
                SQL_DESC_TYPE_NAME,
                wide_buffer.as_mut_ptr().cast(),
                (wide_buffer.len() * 2) as i32,
                &mut wide_length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(wide_length, 16);
        assert_eq!(&wide_buffer[..9], wide("nvarchar").as_slice());
        assert_eq!(wide_buffer[8], 0);
        let mut short = [0u16; 8];
        assert_eq!(
            get_desc_field_w(
                ird,
                2,
                SQL_DESC_TYPE_NAME,
                short.as_mut_ptr().cast(),
                6,
                &mut wide_length,
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(wide_length, 16);
        assert_eq!(&short[..3], &[b'n' as u16, b'v' as u16, 0]);

        assert_eq!(
            get_desc_field(
                ird,
                2,
                SQL_DESC_LOCAL_TYPE_NAME,
                ansi.as_mut_ptr().cast(),
                ansi.len() as i32,
                &mut ansi_length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(ansi_length, 8);
        assert_eq!(&ansi[..9], b"nvarchar\0");
        for field in [
            SQL_DESC_CATALOG_NAME,
            SQL_DESC_SCHEMA_NAME,
            SQL_DESC_TABLE_NAME,
            SQL_DESC_BASE_TABLE_NAME,
            SQL_DESC_BASE_COLUMN_NAME,
        ] {
            assert_eq!(
                get_desc_field(
                    ird,
                    1,
                    field,
                    ansi.as_mut_ptr().cast(),
                    ansi.len() as i32,
                    &mut ansi_length,
                ),
                SQL_SUCCESS
            );
            assert_eq!(ansi_length, 0, "field {field}");
            assert_eq!(ansi[0], 0, "field {field}");
        }

        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}
