#![allow(non_snake_case)]
// ABI test binaries are test-only; clippy's test allowances do not cover
// helper functions outside `#[test]`, and the DLL calls are raw C ABI.
#![allow(clippy::expect_used, clippy::panic, clippy::undocumented_unsafe_blocks)]
#![allow(clippy::too_many_lines)]

mod common;

use common::*;

#[test]
fn allocates_sets_env_attr_and_frees_through_the_dll() {
    let _config = mock_config();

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
    let free_stmt: Symbol<'_, FreeStmtFn> =
        unsafe { library.get(b"SQLFreeStmt\0") }.expect("SQLFreeStmt");
    let cancel: Symbol<'_, CancelFn> = unsafe { library.get(b"SQLCancel\0") }.expect("SQLCancel");
    let cancel_handle: Symbol<'_, CancelHandleFn> =
        unsafe { library.get(b"SQLCancelHandle\0") }.expect("SQLCancelHandle");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();

    // SAFETY: the driver owns whatever it allocates and we free it below.
    unsafe {
        // Environment allocation spawns the sidecar and runs the handshake.
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert!(!env.is_null());

        // ValuePtr is the integer itself for SQL_ATTR_ODBC_VERSION.
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 99usize as *mut c_void, 0),
            SQL_ERROR
        );

        let mut state = [0u8; 6];
        let mut native_error: i32 = 0;
        let mut message = [0u8; 128];
        let mut length: i16 = 0;
        assert_eq!(
            get_diag_rec(
                SQL_HANDLE_ENV,
                env,
                1,
                state.as_mut_ptr(),
                &mut native_error,
                message.as_mut_ptr(),
                message.len() as i16,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(&state[..5], b"HY024");

        // Connection allocation goes through the sidecar.
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);
        assert!(!dbc.is_null());
        assert_ne!(env, dbc);

        // A statement cannot be allocated on a connection that is not open.
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_ERROR);
        assert!(stmt.is_null());
        assert_eq!(
            get_diag_rec(
                SQL_HANDLE_DBC,
                dbc,
                1,
                state.as_mut_ptr(),
                &mut native_error,
                message.as_mut_ptr(),
                message.len() as i16,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(&state[..5], b"08003");

        // Once the connection is open, statement allocation succeeds.
        let mut input = b"DSN=mock;\0".to_vec();
        let mut output = [0u8; 128];
        let mut output_length: i16 = 0;

        // A negative BufferLength is treated as no output buffer: the
        // connection opens, no text is written, and the full length is
        // reported. Test both -1 and SQL_NTS (-3).
        for negative_length in [-1i16, -3i16] {
            let mut untouched = [0xFFu8; 128];
            output_length = -1;
            assert_eq!(
                driver_connect(
                    dbc,
                    std::ptr::null_mut(),
                    input.as_mut_ptr(),
                    -3,
                    untouched.as_mut_ptr(),
                    negative_length,
                    &mut output_length,
                    0,
                ),
                SQL_SUCCESS
            );
            assert_eq!(output_length, 9);
            assert_eq!(untouched, [0xFFu8; 128]);
            assert_eq!(
                diagnostic_return(*get_diag_rec, SQL_HANDLE_DBC, dbc),
                SQL_NO_DATA
            );
            // The connection stays open: a second connect is 08002.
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
                SQL_ERROR
            );
            assert_eq!(
                get_diag_rec(
                    SQL_HANDLE_DBC,
                    dbc,
                    1,
                    state.as_mut_ptr(),
                    &mut native_error,
                    message.as_mut_ptr(),
                    message.len() as i16,
                    &mut length,
                ),
                SQL_SUCCESS
            );
            assert_eq!(&state[..5], b"08002");
            assert_eq!(disconnect(dbc), SQL_SUCCESS);
        }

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
        assert!(!stmt.is_null());

        // Cancellation with nothing in flight succeeds without a frame. A
        // valid ENV handle is HY092; a null, bogus, or wrong-type handle is
        // invalid.
        assert_eq!(cancel(stmt), SQL_SUCCESS);
        assert_eq!(cancel_handle(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(cancel(std::ptr::null_mut()), SQL_INVALID_HANDLE);
        assert_eq!(cancel_handle(SQL_HANDLE_ENV, env), SQL_ERROR);
        assert_eq!(
            get_diag_rec(
                SQL_HANDLE_ENV,
                env,
                1,
                state.as_mut_ptr(),
                &mut native_error,
                message.as_mut_ptr(),
                message.len() as i16,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(&state[..5], b"HY092");
        assert_eq!(
            cancel_handle(SQL_HANDLE_ENV, std::ptr::null_mut()),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            cancel_handle(SQL_HANDLE_ENV, 0xDEAD_BEEF_usize as SqlHandle),
            SQL_INVALID_HANDLE
        );
        assert_eq!(cancel_handle(SQL_HANDLE_STMT, dbc), SQL_INVALID_HANDLE);
        assert_eq!(cancel_handle(SQL_HANDLE_DBC, stmt), SQL_INVALID_HANDLE);
        assert_eq!(cancel_handle(SQL_HANDLE_DESC, stmt), SQL_INVALID_HANDLE);

        // SQLFetch before any execution is a function-sequence error.
        assert_eq!(fetch(stmt), SQL_ERROR);
        assert_eq!(
            get_diag_rec(
                SQL_HANDLE_STMT,
                stmt,
                1,
                state.as_mut_ptr(),
                &mut native_error,
                message.as_mut_ptr(),
                message.len() as i16,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(&state[..5], b"HY010");

        // SQLExecDirect succeeds for a live statement, and a null handle is
        // rejected without touching the text buffer.
        let mut statement_text =
            b"select customer_id from customers order by customer_id\0".to_vec();
        assert_eq!(
            exec_direct(stmt, statement_text.as_mut_ptr(), -3),
            SQL_SUCCESS
        );

        // The mock returns six rows; fetch positions the cursor and SQLGetData
        // reads the first value.
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        let mut value = [0u8; 64];
        let mut indicator: isize = 0;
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
        assert_eq!(indicator, 1);
        assert_eq!(&value[..2], b"1\0");

        // Five more rows, then the seventh fetch reports the end.
        for _ in 0..5 {
            assert_eq!(fetch(stmt), SQL_SUCCESS);
        }
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(fetch(stmt), SQL_NO_DATA);

        assert_eq!(
            exec_direct(std::ptr::null_mut(), statement_text.as_mut_ptr(), -3),
            SQL_INVALID_HANDLE
        );

        // SQLFreeStmt accepts UNBIND and RESET_PARAMS (nothing is bound yet)
        // and rejects an unknown option with HY092.
        assert_eq!(free_stmt(stmt, 99), SQL_ERROR);
        assert_eq!(
            get_diag_rec(
                SQL_HANDLE_STMT,
                stmt,
                1,
                state.as_mut_ptr(),
                &mut native_error,
                message.as_mut_ptr(),
                message.len() as i16,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(&state[..5], b"HY092");
        assert_eq!(free_stmt(stmt, SQL_UNBIND), SQL_SUCCESS);
        assert_eq!(free_stmt(stmt, SQL_RESET_PARAMS), SQL_SUCCESS);

        // SQL_CLOSE discards the cursor; the next fetch is a sequence error.
        assert_eq!(free_stmt(stmt, SQL_CLOSE), SQL_SUCCESS);
        assert_eq!(fetch(stmt), SQL_ERROR);
        assert_eq!(
            get_diag_rec(
                SQL_HANDLE_STMT,
                stmt,
                1,
                state.as_mut_ptr(),
                &mut native_error,
                message.as_mut_ptr(),
                message.len() as i16,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(&state[..5], b"HY010");

        // Wrong type is rejected rather than crashing.
        assert_eq!(free(SQL_HANDLE_ENV, stmt), SQL_INVALID_HANDLE);

        // Children must be freed before their parents.
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_ERROR);

        // SQL_DROP frees the handle; a second free is invalid.
        assert_eq!(free_stmt(stmt, SQL_DROP), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_INVALID_HANDLE);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

/// `SQLGetEnvAttr` through the real DLL: the default and round-tripped ODBC
/// version, the fixed `SQL_ATTR_OUTPUT_NTS`, unused integer arguments, the
/// guarded null output, the `HYC00`/`HY092` mapping, and invalid handles.
#[test]
fn environment_attributes_through_the_dll() {
    let _config = mock_config();
    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let get_env_attr: Symbol<'_, GetAttrFn> =
        unsafe { library.get(b"SQLGetEnvAttr\0") }.expect("SQLGetEnvAttr");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();

    // SAFETY: live handles from the driver; buffers are valid.
    unsafe {
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );

        // A freshly allocated environment reports the ODBC 3 default.
        assert_eq!(
            get_env_uinteger(
                *get_env_attr,
                env,
                SQL_ATTR_ODBC_VERSION,
                4,
                std::ptr::null_mut()
            ),
            (SQL_SUCCESS, 3)
        );
        assert_eq!(
            get_env_uinteger(
                *get_env_attr,
                env,
                SQL_ATTR_OUTPUT_NTS,
                4,
                std::ptr::null_mut()
            ),
            (SQL_SUCCESS, u32::from(SQL_TRUE))
        );

        // The version round-trips.
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 2usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(
            get_env_uinteger(
                *get_env_attr,
                env,
                SQL_ATTR_ODBC_VERSION,
                4,
                std::ptr::null_mut()
            ),
            (SQL_SUCCESS, 2)
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );

        // BufferLength and StringLengthPtr are unused for an integer.
        let mut length: i32 = -777;
        assert_eq!(
            get_env_uinteger(*get_env_attr, env, SQL_ATTR_ODBC_VERSION, 1, &mut length),
            (SQL_SUCCESS, 3)
        );
        assert_eq!(length, -777, "StringLengthPtr is unused");

        // A null ValuePtr is guarded and writes nothing.
        assert_eq!(
            get_env_attr(
                env,
                SQL_ATTR_ODBC_VERSION,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            get_env_attr(
                env,
                SQL_ATTR_OUTPUT_NTS,
                std::ptr::null_mut(),
                4,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );

        // SQL_ATTR_OUTPUT_NTS: SQL_TRUE succeeds and stores no state.
        assert_eq!(
            set_env_attr(
                env,
                SQL_ATTR_OUTPUT_NTS,
                usize::from(SQL_TRUE) as *mut c_void,
                0
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            get_env_uinteger(
                *get_env_attr,
                env,
                SQL_ATTR_OUTPUT_NTS,
                4,
                std::ptr::null_mut()
            ),
            (SQL_SUCCESS, u32::from(SQL_TRUE))
        );

        // SQL_FALSE is HYC00.
        assert_eq!(
            set_env_attr(
                env,
                SQL_ATTR_OUTPUT_NTS,
                usize::from(SQL_FALSE) as *mut c_void,
                0
            ),
            SQL_ERROR
        );
        assert_eq!(
            &diagnostic_state(*get_diag_rec, SQL_HANDLE_ENV, env),
            b"HYC00"
        );

        // Any integer other than SQL_TRUE/SQL_FALSE is HY024.
        for invalid in [2usize, usize::MAX] {
            assert_eq!(
                set_env_attr(env, SQL_ATTR_OUTPUT_NTS, invalid as *mut c_void, 0),
                SQL_ERROR,
                "value {invalid}"
            );
            assert_eq!(
                &diagnostic_state(*get_diag_rec, SQL_HANDLE_ENV, env),
                b"HY024"
            );
        }
        assert_eq!(
            get_env_uinteger(
                *get_env_attr,
                env,
                SQL_ATTR_OUTPUT_NTS,
                4,
                std::ptr::null_mut()
            ),
            (SQL_SUCCESS, u32::from(SQL_TRUE))
        );

        // An unknown environment id stays HY092.
        assert_eq!(
            set_env_attr(env, 12_345, std::ptr::null_mut(), 0),
            SQL_ERROR
        );
        assert_eq!(
            &diagnostic_state(*get_diag_rec, SQL_HANDLE_ENV, env),
            b"HY092"
        );

        // A rejected set keeps the previous version.
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 2usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 99usize as *mut c_void, 0),
            SQL_ERROR
        );
        assert_eq!(
            &diagnostic_state(*get_diag_rec, SQL_HANDLE_ENV, env),
            b"HY024"
        );
        assert_eq!(
            get_env_uinteger(
                *get_env_attr,
                env,
                SQL_ATTR_ODBC_VERSION,
                4,
                std::ptr::null_mut()
            ),
            (SQL_SUCCESS, 2)
        );

        // A connection allocation does not change the stored version.
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);
        assert_eq!(
            get_env_uinteger(
                *get_env_attr,
                env,
                SQL_ATTR_ODBC_VERSION,
                4,
                std::ptr::null_mut()
            ),
            (SQL_SUCCESS, 2)
        );

        // OUTPUT_NTS is allowed after a connection handle is allocated.
        assert_eq!(
            set_env_attr(
                env,
                SQL_ATTR_OUTPUT_NTS,
                usize::from(SQL_TRUE) as *mut c_void,
                0
            ),
            SQL_SUCCESS
        );

        // The ODBC-version set keeps its HY010-after-connection gate.
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_ERROR
        );
        assert_eq!(
            &diagnostic_state(*get_diag_rec, SQL_HANDLE_ENV, env),
            b"HY010"
        );

        // SQL_ATTR_CP_MATCH is valid but implemented by the Driver Manager.
        assert_eq!(
            get_env_uinteger(
                *get_env_attr,
                env,
                SQL_ATTR_CP_MATCH,
                0,
                std::ptr::null_mut()
            )
            .0,
            SQL_ERROR
        );
        assert_eq!(
            &diagnostic_state(*get_diag_rec, SQL_HANDLE_ENV, env),
            b"HYC00"
        );
        // The setter returns the same HYC00: the attribute id is matched
        // before the value, so the defined modes and a null ValuePtr all
        // report the valid-but-unsupported state and store no state.
        for value in [
            SQL_CP_STRICT_MATCH as *mut c_void,
            SQL_CP_RELAXED_MATCH as *mut c_void,
            std::ptr::null_mut(),
        ] {
            assert_eq!(set_env_attr(env, SQL_ATTR_CP_MATCH, value, 0), SQL_ERROR);
            assert_eq!(
                &diagnostic_state(*get_diag_rec, SQL_HANDLE_ENV, env),
                b"HYC00"
            );
        }
        assert_eq!(
            get_env_uinteger(
                *get_env_attr,
                env,
                SQL_ATTR_ODBC_VERSION,
                4,
                std::ptr::null_mut()
            ),
            (SQL_SUCCESS, 2)
        );
        assert_eq!(
            get_env_uinteger(
                *get_env_attr,
                env,
                SQL_ATTR_OUTPUT_NTS,
                4,
                std::ptr::null_mut()
            ),
            (SQL_SUCCESS, u32::from(SQL_TRUE))
        );
        for attribute in [
            12_345,
            SQL_ATTR_ACCESS_MODE,
            SQL_ATTR_CONNECTION_POOLING,
            // Statement attribute id 7 is not an environment attribute.
            SQL_ATTR_CONCURRENCY,
        ] {
            assert_eq!(
                get_env_uinteger(*get_env_attr, env, attribute, 0, std::ptr::null_mut()).0,
                SQL_ERROR,
                "attribute {attribute}"
            );
            assert_eq!(
                &diagnostic_state(*get_diag_rec, SQL_HANDLE_ENV, env),
                b"HY092"
            );
        }

        // Invalid handles: null, wrong type, and a freed token.
        assert_eq!(
            get_env_attr(
                std::ptr::null_mut(),
                SQL_ATTR_ODBC_VERSION,
                std::ptr::null_mut(),
                4,
                std::ptr::null_mut(),
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            get_env_uinteger(
                *get_env_attr,
                dbc,
                SQL_ATTR_ODBC_VERSION,
                4,
                std::ptr::null_mut()
            )
            .0,
            SQL_INVALID_HANDLE
        );
        let mut stale: SqlHandle = std::ptr::null_mut();
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut stale),
            SQL_SUCCESS
        );
        assert_eq!(free(SQL_HANDLE_ENV, stale), SQL_SUCCESS);
        assert_eq!(
            get_env_uinteger(
                *get_env_attr,
                stale,
                SQL_ATTR_ODBC_VERSION,
                4,
                std::ptr::null_mut()
            )
            .0,
            SQL_INVALID_HANDLE
        );

        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

/// `SQLGetEnvAttr` on a config-failed environment through the real DLL: the
/// getter answers from host state with no sidecar frame.
#[test]
fn environment_attributes_through_a_host_only_dll() {
    let _config = DriverConfigFixture::empty();
    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let get_env_attr: Symbol<'_, GetAttrFn> =
        unsafe { library.get(b"SQLGetEnvAttr\0") }.expect("SQLGetEnvAttr");

    let mut env: SqlHandle = std::ptr::null_mut();
    // SAFETY: live handles from the driver; buffers are valid.
    unsafe {
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(
            get_env_uinteger(
                *get_env_attr,
                env,
                SQL_ATTR_ODBC_VERSION,
                4,
                std::ptr::null_mut()
            ),
            (SQL_SUCCESS, 3)
        );
        assert_eq!(
            get_env_uinteger(
                *get_env_attr,
                env,
                SQL_ATTR_OUTPUT_NTS,
                4,
                std::ptr::null_mut()
            ),
            (SQL_SUCCESS, u32::from(SQL_TRUE))
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 2usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(
            get_env_uinteger(
                *get_env_attr,
                env,
                SQL_ATTR_ODBC_VERSION,
                4,
                std::ptr::null_mut()
            ),
            (SQL_SUCCESS, 2)
        );
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

/// `SQLDriverConnectW` through the real DLL: UTF-16 input and echo, WCHAR-counted
/// lengths, truncation, and the shared connect validation.
#[test]
fn driver_connect_w_through_the_dll() {
    let _config = mock_config();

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
    let driver_connect_w: Symbol<'_, DriverConnectWFn> =
        unsafe { library.get(b"SQLDriverConnectW\0") }.expect("SQLDriverConnectW");
    let disconnect: Symbol<'_, DisconnectFn> =
        unsafe { library.get(b"SQLDisconnect\0") }.expect("SQLDisconnect");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut freed_dbc: SqlHandle = std::ptr::null_mut();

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

        // 1. UTF-16 DSN with SQL_NTS connects and echoes the request.
        let mut input = wide("DSN=mock;");
        let mut output = [0u16; 128];
        let mut output_length: i16 = -1;
        assert_eq!(
            driver_connect_w(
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
        assert_eq!(output_length, 9);
        assert_eq!(&output[..9], &input[..9]);
        assert_eq!(output[9], 0);
        assert_eq!(disconnect(dbc), SQL_SUCCESS);

        // 2. A non-ASCII value survives the UTF-16 -> UTF-8 -> UTF-16 boundary.
        let mut non_ascii = wide("DSN=café;");
        assert_eq!(
            driver_connect_w(
                dbc,
                std::ptr::null_mut(),
                non_ascii.as_mut_ptr(),
                -3,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(output_length, 9);
        assert_eq!(&output[..9], &non_ascii[..9]);
        assert_eq!(disconnect(dbc), SQL_SUCCESS);

        // 3. An explicit length of 9 selects a prefix and ignores trailing junk.
        let mut with_junk = wide("DSN=mock;JUNK");
        assert_eq!(
            driver_connect_w(
                dbc,
                std::ptr::null_mut(),
                with_junk.as_mut_ptr(),
                9,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(output_length, 9);
        assert_eq!(&output[..9], &with_junk[..9]);
        assert_eq!(disconnect(dbc), SQL_SUCCESS);

        // 4. A 5-unit buffer copies 4 units + NUL and posts 01004.
        let mut small = [0xFFFFu16; 5];
        assert_eq!(
            driver_connect_w(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                small.as_mut_ptr(),
                small.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(output_length, 9);
        assert_eq!(
            small,
            [b'D' as u16, b'S' as u16, b'N' as u16, b'=' as u16, 0]
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"01004"
        );
        assert_eq!(disconnect(dbc), SQL_SUCCESS);

        // 5. A null output pointer still reports the full unit count.
        assert_eq!(
            driver_connect_w(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(output_length, 9);
        assert_eq!(disconnect(dbc), SQL_SUCCESS);

        // 6. A negative input length other than SQL_NTS is HY090.
        assert_eq!(
            driver_connect_w(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -5,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"HY090"
        );

        // 7. A negative output length is treated as no output buffer: the
        // connection opens, no text is written, and the full length is
        // reported. Test both -1 and SQL_NTS (-3).
        let mut untouched = [0xFFFFu16; 128];
        output_length = -1;
        assert_eq!(
            driver_connect_w(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                untouched.as_mut_ptr(),
                -1,
                &mut output_length,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(output_length, 9);
        assert_eq!(untouched, [0xFFFFu16; 128]);
        assert_eq!(
            diagnostic_return(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            SQL_NO_DATA
        );
        assert_eq!(disconnect(dbc), SQL_SUCCESS);

        untouched = [0xFFFFu16; 128];
        output_length = -1;
        assert_eq!(
            driver_connect_w(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                untouched.as_mut_ptr(),
                -3,
                &mut output_length,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(output_length, 9);
        assert_eq!(untouched, [0xFFFFu16; 128]);
        assert_eq!(
            diagnostic_return(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            SQL_NO_DATA
        );

        // 8. Reconnecting the open DBC is 08002.
        assert_eq!(
            driver_connect_w(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"08002"
        );
        assert_eq!(disconnect(dbc), SQL_SUCCESS);

        // 9. An empty UTF-16 string is 08001.
        let mut empty = wide("");
        assert_eq!(
            driver_connect_w(
                dbc,
                std::ptr::null_mut(),
                empty.as_mut_ptr(),
                -3,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"08001"
        );

        // 10. A null DBC and a stale/freed DBC are invalid handles.
        assert_eq!(
            driver_connect_w(
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut freed_dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, freed_dbc), SQL_SUCCESS);
        assert_eq!(
            driver_connect_w(
                freed_dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_INVALID_HANDLE
        );

        // 11. BufferLength 0 writes no text and still reports the length.
        let mut untouched = [0xFFFFu16; 8];
        assert_eq!(
            driver_connect_w(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                untouched.as_mut_ptr(),
                0,
                &mut output_length,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(output_length, 9);
        assert_eq!(untouched, [0xFFFFu16; 8]);

        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

/// `SQLConnectW` through the real DLL: UTF-16 `ServerName`/`UserName`/
/// `Authentication`, `SQLWCHAR`-counted lengths, connection-string quoting, and
/// the shared connect validation. The built request string is asserted through
/// the mock's report file.
#[test]
fn connect_w_through_the_dll() {
    let mock = mock_path();

    let temp = tempfile::tempdir().expect("tempdir");
    let _config = mock_config_at(&mock);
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
    let connect_w: Symbol<'_, ConnectWFn> =
        unsafe { library.get(b"SQLConnectW\0") }.expect("SQLConnectW");
    let disconnect: Symbol<'_, DisconnectFn> =
        unsafe { library.get(b"SQLDisconnect\0") }.expect("SQLDisconnect");

    // The mock appends one line per `connect`; the last non-auth line is the
    // request string it received (`auth <kind>` lines follow the wire line).
    let last_report_line = || -> String {
        std::fs::read_to_string(&report)
            .expect("read mock report")
            .lines()
            .rfind(|line| !line.starts_with("auth "))
            .unwrap_or_default()
            .to_owned()
    };

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut freed_dbc: SqlHandle = std::ptr::null_mut();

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

        // 1. UTF-16 DSN with SQL_NTS and null credentials.
        let mut server = wide("mock");
        assert_eq!(
            connect_w(
                dbc,
                server.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(last_report_line(), "DSN=mock;");
        assert_eq!(disconnect(dbc), SQL_SUCCESS);

        // 2. An explicit length counts SQLWCHAR units, not bytes.
        assert_eq!(
            connect_w(
                dbc,
                server.as_mut_ptr(),
                4,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0
            ),
            SQL_SUCCESS
        );
        assert_eq!(last_report_line(), "DSN=mock;");
        assert_eq!(disconnect(dbc), SQL_SUCCESS);

        // 3. Credentials become UID=/auth material; the wire string omits PWD.
        let mut user = wide("user");
        let mut auth = wide("secret");
        assert_eq!(
            connect_w(
                dbc,
                server.as_mut_ptr(),
                -3,
                user.as_mut_ptr(),
                -3,
                auth.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(last_report_line(), "DSN=mock;UID=user;");
        assert_eq!(disconnect(dbc), SQL_SUCCESS);

        // 4. A non-ASCII value survives UTF-16 -> UTF-8.
        let mut non_ascii = wide("café");
        assert_eq!(
            connect_w(
                dbc,
                non_ascii.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(last_report_line(), "DSN=café;");
        assert_eq!(disconnect(dbc), SQL_SUCCESS);

        // 5. A surrogate pair is two units; explicit length 2 keeps it intact.
        let mut emoji = wide("😀");
        assert_eq!(
            connect_w(
                dbc,
                emoji.as_mut_ptr(),
                2,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0
            ),
            SQL_SUCCESS
        );
        assert_eq!(last_report_line(), "DSN=😀;");
        assert_eq!(disconnect(dbc), SQL_SUCCESS);

        // 6. Special characters are braced and `}` is doubled.
        let mut special = wide("a;b}");
        assert_eq!(
            connect_w(
                dbc,
                special.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(last_report_line(), "DSN={a;b}}};");
        assert_eq!(disconnect(dbc), SQL_SUCCESS);

        // 7. A null ServerName reads as empty; the null check precedes the
        // length check, so -5 is IM002 rather than HY090.
        assert_eq!(
            connect_w(
                dbc,
                std::ptr::null_mut(),
                -5,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"IM002"
        );

        // 8. An empty ServerName is IM002.
        let mut empty = wide("");
        assert_eq!(
            connect_w(
                dbc,
                empty.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"IM002"
        );

        // 9. A whitespace-only ServerName trims to empty and is IM002.
        let mut whitespace = wide("  ");
        assert_eq!(
            connect_w(
                dbc,
                whitespace.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"IM002"
        );

        // 10. A negative NameLength1 other than SQL_NTS is HY090.
        assert_eq!(
            connect_w(
                dbc,
                server.as_mut_ptr(),
                -5,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"HY090"
        );

        // 11. The ordered reads report a bad user length even with a valid
        // server.
        assert_eq!(
            connect_w(
                dbc,
                server.as_mut_ptr(),
                -3,
                user.as_mut_ptr(),
                -5,
                std::ptr::null_mut(),
                0
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"HY090"
        );

        // 12. A second connect on the open DBC is 08002; an empty ServerName
        // while it is still open is IM002, checked before connect.
        assert_eq!(
            connect_w(
                dbc,
                server.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0
            ),
            SQL_SUCCESS
        );
        assert_eq!(last_report_line(), "DSN=mock;");
        assert_eq!(
            connect_w(
                dbc,
                server.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"08002"
        );
        assert_eq!(
            connect_w(
                dbc,
                empty.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"IM002"
        );
        assert_eq!(disconnect(dbc), SQL_SUCCESS);

        // 13. A null DBC and a stale/freed DBC are invalid handles.
        assert_eq!(
            connect_w(
                std::ptr::null_mut(),
                server.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut freed_dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, freed_dbc), SQL_SUCCESS);
        assert_eq!(
            connect_w(
                freed_dbc,
                server.as_mut_ptr(),
                -3,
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
}

#[test]
fn end_tran_through_the_dll() {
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
    let fetch: Symbol<'_, FetchFn> = unsafe { library.get(b"SQLFetch\0") }.expect("SQLFetch");
    let get_data: Symbol<'_, GetDataFn> =
        unsafe { library.get(b"SQLGetData\0") }.expect("SQLGetData");
    let num_result_cols: Symbol<'_, NumResultColsFn> =
        unsafe { library.get(b"SQLNumResultCols\0") }.expect("SQLNumResultCols");
    let row_count: Symbol<'_, RowCountFn> =
        unsafe { library.get(b"SQLRowCount\0") }.expect("SQLRowCount");
    let close_cursor: Symbol<'_, CloseCursorFn> =
        unsafe { library.get(b"SQLCloseCursor\0") }.expect("SQLCloseCursor");
    let set_connect_attr: Symbol<'_, SetAttrFn> =
        unsafe { library.get(b"SQLSetConnectAttr\0") }.expect("SQLSetConnectAttr");
    let get_functions: Symbol<'_, GetFunctionsFn> =
        unsafe { library.get(b"SQLGetFunctions\0") }.expect("SQLGetFunctions");
    let end_tran: Symbol<'_, EndTranFn> =
        unsafe { library.get(b"SQLEndTran\0") }.expect("SQLEndTran");

    // --- 1. Export surface: no SQLTransact, only SQLEndTran ---
    let transact: Result<Symbol<'_, unsafe extern "system" fn()>, _> =
        unsafe { library.get(b"SQLTransact\0") };
    assert!(transact.is_err(), "SQLTransact must not be exported");

    // --- 2. A config-failed environment is host-local and succeeds ---
    {
        let _failed_config = DriverConfigFixture::unusable();
        // SAFETY: live handles from the driver; the config-failed environment
        // has no sidecar.
        unsafe {
            let (env, dbc) = config_failed_handles(*alloc, *set_env_attr);
            assert_eq!(end_tran(SQL_HANDLE_ENV, env, SQL_COMMIT), SQL_SUCCESS);
            assert_eq!(end_tran(SQL_HANDLE_DBC, dbc, SQL_COMMIT), SQL_ERROR);
            assert_eq!(
                diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
                *b"08003"
            );
            assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
        }
    }

    // The remaining steps use the mock sidecar.
    let mock = mock_path();
    let _config = mock_config_at(&mock);

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut env_empty: SqlHandle = std::ptr::null_mut();
    let mut dbc_a: SqlHandle = std::ptr::null_mut();
    let mut dbc_b: SqlHandle = std::ptr::null_mut();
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
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc_a), SQL_SUCCESS);
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc_b), SQL_SUCCESS);

        // --- 3. Unconnected DBC, then connected commit/rollback no-ops ---
        assert_eq!(end_tran(SQL_HANDLE_DBC, dbc_a, SQL_COMMIT), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc_a),
            *b"08003"
        );
        assert_eq!(end_tran(SQL_HANDLE_DBC, dbc_a, SQL_ROLLBACK), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc_a),
            *b"08003"
        );

        let mut input = b"DSN=mock;\0".to_vec();
        let mut output = [0u8; 128];
        let mut output_length: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc_b,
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
        for _ in 0..2 {
            assert_eq!(end_tran(SQL_HANDLE_DBC, dbc_b, SQL_COMMIT), SQL_SUCCESS);
            assert_eq!(end_tran(SQL_HANDLE_DBC, dbc_b, SQL_ROLLBACK), SQL_SUCCESS);
        }

        // --- 5. ENV scope over one connected and one unconnected DBC ---
        assert_eq!(end_tran(SQL_HANDLE_ENV, env, SQL_COMMIT), SQL_SUCCESS);
        assert_eq!(end_tran(SQL_HANDLE_ENV, env, SQL_ROLLBACK), SQL_SUCCESS);

        // Two connected DBCs.
        assert_eq!(
            driver_connect(
                dbc_a,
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
        assert_eq!(end_tran(SQL_HANDLE_ENV, env, SQL_COMMIT), SQL_SUCCESS);

        // --- 4. A disconnected DBC is 08003; ENV scope still succeeds ---
        assert_eq!(disconnect(dbc_a), SQL_SUCCESS);
        assert_eq!(end_tran(SQL_HANDLE_DBC, dbc_a, SQL_ROLLBACK), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc_a),
            *b"08003"
        );
        assert_eq!(end_tran(SQL_HANDLE_ENV, env, SQL_COMMIT), SQL_SUCCESS);

        // --- 7. Commit and rollback preserve an open cursor ---
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc_b, &mut stmt), SQL_SUCCESS);
        let mut text = b"select customer_id, name from customers order by customer_id\0".to_vec();
        assert_eq!(exec_direct(stmt, text.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(end_tran(SQL_HANDLE_DBC, dbc_b, SQL_COMMIT), SQL_SUCCESS);
        assert_eq!(end_tran(SQL_HANDLE_DBC, dbc_b, SQL_ROLLBACK), SQL_SUCCESS);

        let mut columns: i16 = 0;
        assert_eq!(num_result_cols(stmt, &mut columns), SQL_SUCCESS);
        assert_eq!(columns, 2);
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        let mut value = [0u8; 64];
        let mut indicator: isize = 0;
        assert_eq!(
            get_data(
                stmt,
                1,
                SQL_C_CHAR,
                value.as_mut_ptr().cast(),
                value.len() as isize,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        // The commit and rollback left the cursor on the second row rather
        // than rewinding it or invalidating it.
        assert_eq!(&value[..2], b"2\0");
        assert_eq!(indicator, 1);
        let mut name = [0u8; 64];
        let mut name_indicator: isize = 0;
        assert_eq!(
            get_data(
                stmt,
                2,
                SQL_C_CHAR,
                name.as_mut_ptr().cast(),
                name.len() as isize,
                &mut name_indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!(&name[..4], b"Bob\0");
        assert_eq!(name_indicator, 3);
        let mut row_count_value: isize = 0;
        assert_eq!(row_count(stmt, &mut row_count_value), SQL_SUCCESS);
        assert_eq!(row_count_value, -1);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // --- 8. A prepared statement survives a rollback ---
        let mut prepared =
            b"select customer_id, name from customers order by customer_id\0".to_vec();
        assert_eq!(prepare(stmt, prepared.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(end_tran(SQL_HANDLE_DBC, dbc_b, SQL_ROLLBACK), SQL_SUCCESS);
        assert_eq!(execute(stmt), SQL_SUCCESS);
        assert_eq!(num_result_cols(stmt, &mut columns), SQL_SUCCESS);
        assert_eq!(columns, 2);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // --- 9. Invalid CompletionType is HY012 on the resolved handle ---
        assert_eq!(end_tran(SQL_HANDLE_DBC, dbc_b, 2), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc_b),
            *b"HY012"
        );
        assert_eq!(end_tran(SQL_HANDLE_DBC, dbc_b, -1), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc_b),
            *b"HY012"
        );
        assert_eq!(end_tran(SQL_HANDLE_ENV, env, 2), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_ENV, env),
            *b"HY012"
        );

        // --- 10. Invalid HandleType is HY092 on the resolved handle ---
        for handle_type in [0i16, SQL_HANDLE_STMT, 99] {
            assert_eq!(
                end_tran(handle_type, dbc_b, SQL_COMMIT),
                SQL_ERROR,
                "HandleType {handle_type}"
            );
            assert_eq!(
                diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc_b),
                *b"HY092"
            );
        }
        assert_eq!(end_tran(SQL_HANDLE_STMT, stmt, SQL_COMMIT), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY092"
        );

        // --- 11. Invalid handles post no diagnostic ---
        assert_eq!(end_tran(SQL_HANDLE_DBC, dbc_b, SQL_COMMIT), SQL_SUCCESS);
        assert_eq!(
            diagnostic_return(*get_diag_rec, SQL_HANDLE_DBC, dbc_b),
            SQL_NO_DATA
        );

        assert_eq!(
            end_tran(SQL_HANDLE_DBC, std::ptr::null_mut(), SQL_COMMIT),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            diagnostic_return(*get_diag_rec, SQL_HANDLE_DBC, dbc_b),
            SQL_NO_DATA
        );

        let mut freed_dbc: SqlHandle = std::ptr::null_mut();
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut freed_dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, freed_dbc), SQL_SUCCESS);
        assert_eq!(
            end_tran(SQL_HANDLE_DBC, freed_dbc, SQL_COMMIT),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            diagnostic_return(*get_diag_rec, SQL_HANDLE_DBC, dbc_b),
            SQL_NO_DATA
        );

        let mut freed_env: SqlHandle = std::ptr::null_mut();
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut freed_env),
            SQL_SUCCESS
        );
        assert_eq!(free(SQL_HANDLE_ENV, freed_env), SQL_SUCCESS);
        assert_eq!(
            end_tran(SQL_HANDLE_ENV, freed_env, SQL_COMMIT),
            SQL_INVALID_HANDLE
        );

        assert_eq!(end_tran(SQL_HANDLE_ENV, env, SQL_COMMIT), SQL_SUCCESS);
        assert_eq!(
            diagnostic_return(*get_diag_rec, SQL_HANDLE_ENV, env),
            SQL_NO_DATA
        );
        assert_eq!(
            end_tran(SQL_HANDLE_DBC, env, SQL_COMMIT),
            SQL_INVALID_HANDLE,
            "an ENV token with HandleType DBC"
        );
        assert_eq!(
            end_tran(SQL_HANDLE_ENV, dbc_b, SQL_COMMIT),
            SQL_INVALID_HANDLE,
            "a DBC token with HandleType ENV"
        );
        assert_eq!(
            diagnostic_return(*get_diag_rec, SQL_HANDLE_ENV, env),
            SQL_NO_DATA
        );

        // --- 12. Precedence ---
        assert_eq!(
            end_tran(99, std::ptr::null_mut(), 99),
            SQL_INVALID_HANDLE,
            "token resolution precedes HandleType and CompletionType"
        );
        assert_eq!(
            end_tran(99, freed_dbc, 99),
            SQL_INVALID_HANDLE,
            "a freed token precedes HandleType"
        );
        assert_eq!(
            end_tran(99, dbc_b, 99),
            SQL_ERROR,
            "HandleType precedes CompletionType"
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc_b),
            *b"HY092"
        );
        assert_eq!(
            end_tran(SQL_HANDLE_DBC, dbc_a, 99),
            SQL_ERROR,
            "CompletionType precedes the connection check"
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc_a),
            *b"HY012"
        );

        // --- 13. Success clears the resolved handle's diagnostics ---
        assert_eq!(
            set_connect_attr(dbc_b, SQL_ATTR_ACCESS_MODE, 99usize as *mut c_void, 0),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc_b),
            *b"HY024"
        );
        assert_eq!(end_tran(SQL_HANDLE_DBC, dbc_b, SQL_COMMIT), SQL_SUCCESS);
        assert_eq!(
            diagnostic_return(*get_diag_rec, SQL_HANDLE_DBC, dbc_b),
            SQL_NO_DATA
        );

        assert_eq!(
            set_env_attr(env, 12_345, std::ptr::null_mut(), 0),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_ENV, env),
            *b"HY092"
        );
        assert_eq!(end_tran(SQL_HANDLE_ENV, env, SQL_COMMIT), SQL_SUCCESS);
        assert_eq!(
            diagnostic_return(*get_diag_rec, SQL_HANDLE_ENV, env),
            SQL_NO_DATA
        );

        // --- 14. SQLGetFunctions reports id 1005 as supported ---
        let mut supported: u16 = 0;
        assert_eq!(
            get_functions(dbc_b, SQL_API_SQLENDTRAN, &mut supported),
            SQL_SUCCESS
        );
        assert_eq!(supported, SQL_TRUE);

        let mut bitmap = vec![0u16; SQL_API_ODBC3_ALL_FUNCTIONS_SIZE];
        assert_eq!(
            get_functions(dbc_b, SQL_API_ODBC3_ALL_FUNCTIONS, bitmap.as_mut_ptr()),
            SQL_SUCCESS
        );
        assert!(sql_func_exists(&bitmap, SQL_API_SQLENDTRAN));
        let set_bits: usize = bitmap.iter().map(|word| word.count_ones() as usize).sum();
        assert_eq!(set_bits, 67, "the supported-function surface drifted");

        let mut array = vec![0u16; SQL_API_ALL_FUNCTIONS_SIZE];
        assert_eq!(
            get_functions(dbc_b, SQL_API_ALL_FUNCTIONS, array.as_mut_ptr()),
            SQL_SUCCESS
        );
        assert_eq!(array[23], SQL_FALSE, "SQL_API_SQLTRANSACT (23)");
        let represented = array.iter().filter(|value| **value == SQL_TRUE).count();
        assert_eq!(represented, 47, "the ODBC2 array surface drifted");

        // --- 6. An environment with no connections succeeds ---
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env_empty),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env_empty, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(end_tran(SQL_HANDLE_ENV, env_empty, SQL_COMMIT), SQL_SUCCESS);
        assert_eq!(
            end_tran(SQL_HANDLE_ENV, env_empty, SQL_ROLLBACK),
            SQL_SUCCESS
        );

        // --- 15. Teardown ---
        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc_a), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc_b), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env_empty), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }

    // ===== Forwarding (ADR 0036 decision 8) =====
    drop(_config);

    let get_connect_attr: Symbol<'_, GetAttrFn> =
        unsafe { library.get(b"SQLGetConnectAttr\0") }.expect("SQLGetConnectAttr");
    let get_info: Symbol<'_, GetInfoFn> =
        unsafe { library.get(b"SQLGetInfo\0") }.expect("SQLGetInfo");
    let cancel_handle: Symbol<'_, CancelHandleFn> =
        unsafe { library.get(b"SQLCancelHandle\0") }.expect("SQLCancelHandle");
    let bind_parameter: Symbol<'_, BindParameterFn> =
        unsafe { library.get(b"SQLBindParameter\0") }.expect("SQLBindParameter");

    let temp = tempfile::tempdir().expect("tempdir");
    let report = temp.path().join("report.log");
    let env_guard = EnvGuard::new();
    env_guard.set("MOCK_SIDECAR_REPORT", &report);
    env_guard.set("MOCK_SIDECAR_TRANSACTIONS", "1");
    for name in [
        "MOCK_SIDECAR_WITHHOLD_TXN_CAPABLE",
        "MOCK_SIDECAR_TXN_CAPABLE",
        "MOCK_SIDECAR_MODE",
        "MOCK_SIDECAR_SQLSTATE",
        "MOCK_SIDECAR_MESSAGE",
        "MOCK_SIDECAR_END_TRAN_NO_DATA",
        "MOCK_SIDECAR_END_TRAN_UNEXPECTED",
    ] {
        env_guard.remove(name);
    }

    let frames = |line: &'static str| -> usize {
        std::fs::read_to_string(&report)
            .unwrap_or_default()
            .lines()
            .filter(|candidate| *candidate == line)
            .count()
    };
    let open_env = || -> (SqlHandle, SqlHandle) {
        let mut env: SqlHandle = std::ptr::null_mut();
        let mut dbc: SqlHandle = std::ptr::null_mut();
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
        }
        (env, dbc)
    };
    let connect_mock = |dbc: SqlHandle| -> SqlReturn {
        let mut input = b"DSN=mock;\0".to_vec();
        let mut output = [0u8; 128];
        let mut output_length: i16 = 0;
        // SAFETY: live DBC handle; buffers are sized for the call.
        unsafe {
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            )
        }
    };
    let set_off = |dbc: SqlHandle| -> SqlReturn {
        // SAFETY: live DBC handle.
        unsafe {
            set_connect_attr(
                dbc,
                SQL_ATTR_AUTOCOMMIT,
                SQL_AUTOCOMMIT_OFF as *mut c_void,
                0,
            )
        }
    };
    let get_autocommit = |dbc: SqlHandle| -> (SqlReturn, u32) {
        let mut value: u32 = u32::MAX;
        let mut length: i32 = 0;
        // SAFETY: live DBC handle; the output buffer is a SQLUINTEGER.
        let return_code = unsafe {
            get_connect_attr(
                dbc,
                SQL_ATTR_AUTOCOMMIT,
                std::ptr::addr_of_mut!(value).cast(),
                4,
                &mut length,
            )
        };
        (return_code, value)
    };
    let get_info_u16 = |dbc: SqlHandle, info_type: u16| -> (SqlReturn, u16, i16) {
        let mut value: u16 = u16::MAX;
        let mut length: i16 = -7;
        // SAFETY: live DBC handle; the output buffer is a SQLUSMALLINT.
        let return_code = unsafe {
            get_info(
                dbc,
                info_type,
                std::ptr::addr_of_mut!(value).cast(),
                0,
                &mut length,
            )
        };
        (return_code, value, length)
    };
    let get_info_u32 = |dbc: SqlHandle, info_type: u16| -> (SqlReturn, u32, i16) {
        let mut value: u32 = u32::MAX;
        let mut length: i16 = -7;
        // SAFETY: live DBC handle; the output buffer is a SQLUINTEGER.
        let return_code = unsafe {
            get_info(
                dbc,
                info_type,
                std::ptr::addr_of_mut!(value).cast(),
                0,
                &mut length,
            )
        };
        (return_code, value, length)
    };
    let get_dbms_name = |dbc: SqlHandle| -> SqlReturn {
        let mut value = [0u8; 64];
        let mut length: i16 = 0;
        // SAFETY: live DBC handle; the buffer is sized for the name.
        unsafe {
            get_info(
                dbc,
                17,
                value.as_mut_ptr().cast(),
                value.len() as i16,
                &mut length,
            )
        }
    };
    let exec_customers = |stmt: SqlHandle| -> SqlReturn {
        let mut text = b"select customer_id, name from customers order by customer_id\0".to_vec();
        // SAFETY: live STMT handle; the text is NUL-terminated.
        unsafe { exec_direct(stmt, text.as_mut_ptr(), -3) }
    };

    // SAFETY: every call below passes live handles the driver allocated and
    // buffers sized for the call.
    unsafe {
        let _txn_config = mock_config_at(&mock);

        // --- 17. Capability, attributes, commit/rollback, isolation, autocommit ON no-wire ---
        {
            let (env, dbc) = open_env();
            assert_eq!(connect_mock(dbc), SQL_SUCCESS);

            assert_eq!(
                get_info_u16(dbc, SQL_TXN_CAPABLE),
                (SQL_SUCCESS, SQL_TC_DML, 2)
            );
            let (rc, value, length) = get_info_u32(dbc, SQL_SQL_CONFORMANCE);
            assert_eq!((rc, value, length), (SQL_SUCCESS, SQL_SC_SQL92_ENTRY, 4));
            assert_eq!(
                get_info_u32(dbc, SQL_DEFAULT_TXN_ISOLATION),
                (SQL_SUCCESS, SQL_TXN_READ_COMMITTED as u32, 4)
            );
            assert_eq!(
                get_info_u32(dbc, SQL_TXN_ISOLATION_OPTION),
                (SQL_SUCCESS, SQL_TXN_READ_COMMITTED as u32, 4)
            );
            assert_eq!(
                get_info_u16(dbc, SQL_CURSOR_COMMIT_BEHAVIOR),
                (SQL_SUCCESS, SQL_CB_PRESERVE, 2)
            );
            assert_eq!(
                get_info_u16(dbc, SQL_CURSOR_ROLLBACK_BEHAVIOR),
                (SQL_SUCCESS, SQL_CB_PRESERVE, 2)
            );

            assert_eq!(get_autocommit(dbc), (SQL_SUCCESS, SQL_AUTOCOMMIT_ON as u32));
            let set_before = frames("request set_attribute");
            assert_eq!(set_off(dbc), SQL_SUCCESS);
            assert_eq!(
                get_autocommit(dbc),
                (SQL_SUCCESS, SQL_AUTOCOMMIT_OFF as u32)
            );
            assert_eq!(frames("request set_attribute"), set_before + 1);

            assert_eq!(
                set_connect_attr(dbc, SQL_ATTR_AUTOCOMMIT, 7usize as *mut c_void, 0),
                SQL_ERROR
            );
            assert_eq!(
                diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
                *b"HY024"
            );
            assert_eq!(
                get_autocommit(dbc),
                (SQL_SUCCESS, SQL_AUTOCOMMIT_OFF as u32)
            );

            assert_eq!(
                set_connect_attr(
                    dbc,
                    SQL_ATTR_TXN_ISOLATION,
                    SQL_TXN_READ_COMMITTED as *mut c_void,
                    0,
                ),
                SQL_SUCCESS
            );
            assert_eq!(
                set_connect_attr(
                    dbc,
                    SQL_ATTR_TXN_ISOLATION,
                    SQL_TXN_SERIALIZABLE as *mut c_void,
                    0,
                ),
                SQL_ERROR
            );
            assert_eq!(
                diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
                *b"HYC00"
            );
            assert_eq!(
                set_connect_attr(dbc, SQL_ATTR_TXN_ISOLATION, 99usize as *mut c_void, 0),
                SQL_ERROR
            );
            assert_eq!(
                diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
                *b"HY024"
            );

            let mut stmt: SqlHandle = std::ptr::null_mut();
            assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);
            assert_eq!(exec_customers(stmt), SQL_SUCCESS);
            assert_eq!(
                set_connect_attr(
                    dbc,
                    SQL_ATTR_TXN_ISOLATION,
                    SQL_TXN_READ_COMMITTED as *mut c_void,
                    0,
                ),
                SQL_ERROR
            );
            assert_eq!(
                diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
                *b"HY011"
            );
            assert_eq!(close_cursor(stmt), SQL_SUCCESS);

            let end_before = frames("request end_tran");
            assert_eq!(end_tran(SQL_HANDLE_DBC, dbc, SQL_COMMIT), SQL_SUCCESS);
            assert_eq!(frames("request end_tran"), end_before + 1);
            assert_eq!(
                diagnostic_return(*get_diag_rec, SQL_HANDLE_DBC, dbc),
                SQL_NO_DATA
            );

            assert_eq!(exec_customers(stmt), SQL_SUCCESS);
            assert_eq!(end_tran(SQL_HANDLE_DBC, dbc, SQL_ROLLBACK), SQL_SUCCESS);
            assert_eq!(frames("request end_tran"), end_before + 2);
            assert_eq!(close_cursor(stmt), SQL_SUCCESS);

            assert_eq!(end_tran(SQL_HANDLE_DBC, dbc, SQL_COMMIT), SQL_SUCCESS);
            assert_eq!(frames("request end_tran"), end_before + 3);

            assert_eq!(end_tran(SQL_HANDLE_DBC, dbc, 2), SQL_ERROR);
            assert_eq!(
                diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
                *b"HY012"
            );
            assert_eq!(end_tran(SQL_HANDLE_DBC, dbc, -1), SQL_ERROR);
            assert_eq!(
                diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
                *b"HY012"
            );
            assert_eq!(frames("request end_tran"), end_before + 3);

            assert_eq!(exec_customers(stmt), SQL_SUCCESS);
            let set_before = frames("request set_attribute");
            assert_eq!(
                set_connect_attr(
                    dbc,
                    SQL_ATTR_AUTOCOMMIT,
                    SQL_AUTOCOMMIT_ON as *mut c_void,
                    0,
                ),
                SQL_SUCCESS
            );
            assert_eq!(get_autocommit(dbc), (SQL_SUCCESS, SQL_AUTOCOMMIT_ON as u32));
            assert_eq!(frames("request set_attribute"), set_before + 1);
            assert_eq!(end_tran(SQL_HANDLE_DBC, dbc, SQL_COMMIT), SQL_SUCCESS);
            assert_eq!(frames("request end_tran"), end_before + 3);
            assert_eq!(close_cursor(stmt), SQL_SUCCESS);

            assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
            assert_eq!(disconnect(dbc), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
        }

        // --- 18. Cursor and prepared state preserved across forwarded commit/rollback ---
        {
            let (env, dbc) = open_env();
            assert_eq!(connect_mock(dbc), SQL_SUCCESS);
            assert_eq!(set_off(dbc), SQL_SUCCESS);
            let mut stmt: SqlHandle = std::ptr::null_mut();
            assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);
            assert_eq!(exec_customers(stmt), SQL_SUCCESS);
            assert_eq!(fetch(stmt), SQL_SUCCESS);
            assert_eq!(end_tran(SQL_HANDLE_DBC, dbc, SQL_COMMIT), SQL_SUCCESS);
            let mut columns: i16 = 0;
            assert_eq!(num_result_cols(stmt, &mut columns), SQL_SUCCESS);
            assert_eq!(columns, 2);
            assert_eq!(fetch(stmt), SQL_SUCCESS);
            let mut value = [0u8; 64];
            let mut indicator: isize = 0;
            assert_eq!(
                get_data(
                    stmt,
                    1,
                    SQL_C_CHAR,
                    value.as_mut_ptr().cast(),
                    value.len() as isize,
                    &mut indicator,
                ),
                SQL_SUCCESS
            );
            assert_eq!(&value[..2], b"2\0");
            assert_eq!(indicator, 1);
            let mut name = [0u8; 64];
            let mut name_indicator: isize = 0;
            assert_eq!(
                get_data(
                    stmt,
                    2,
                    SQL_C_CHAR,
                    name.as_mut_ptr().cast(),
                    name.len() as isize,
                    &mut name_indicator,
                ),
                SQL_SUCCESS
            );
            assert_eq!(&name[..4], b"Bob\0");
            assert_eq!(name_indicator, 3);
            let mut row_count_value: isize = 0;
            assert_eq!(row_count(stmt, &mut row_count_value), SQL_SUCCESS);
            assert_eq!(row_count_value, -1);
            assert_eq!(close_cursor(stmt), SQL_SUCCESS);

            let mut prepared =
                b"select customer_id, name from customers order by customer_id\0".to_vec();
            assert_eq!(prepare(stmt, prepared.as_mut_ptr(), -3), SQL_SUCCESS);
            assert_eq!(end_tran(SQL_HANDLE_DBC, dbc, SQL_ROLLBACK), SQL_SUCCESS);
            assert_eq!(execute(stmt), SQL_SUCCESS);
            assert_eq!(num_result_cols(stmt, &mut columns), SQL_SUCCESS);
            assert_eq!(columns, 2);
            assert_eq!(close_cursor(stmt), SQL_SUCCESS);
            assert_eq!(end_tran(SQL_HANDLE_DBC, dbc, SQL_COMMIT), SQL_SUCCESS);

            assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
            assert_eq!(disconnect(dbc), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
        }

        // --- 19. SQL_NEED_DATA HY010 gate (DBC and ENV) ---
        {
            let (env, dbc_a) = open_env();
            let mut dbc_b: SqlHandle = std::ptr::null_mut();
            assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc_b), SQL_SUCCESS);
            assert_eq!(connect_mock(dbc_a), SQL_SUCCESS);
            assert_eq!(connect_mock(dbc_b), SQL_SUCCESS);
            assert_eq!(set_off(dbc_a), SQL_SUCCESS);
            assert_eq!(set_off(dbc_b), SQL_SUCCESS);

            let mut stmt_a: SqlHandle = std::ptr::null_mut();
            assert_eq!(alloc(SQL_HANDLE_STMT, dbc_a, &mut stmt_a), SQL_SUCCESS);
            let mut indicator: isize = SQL_DATA_AT_EXEC;
            assert_eq!(
                bind_parameter(
                    stmt_a,
                    1,
                    SQL_PARAM_INPUT,
                    SQL_C_CHAR,
                    SQL_VARCHAR,
                    10,
                    0,
                    std::ptr::dangling_mut::<c_void>(),
                    0,
                    &mut indicator,
                ),
                SQL_SUCCESS
            );
            let mut need_data_text = b"select name from customers where customer_id = ?\0".to_vec();
            assert_eq!(
                exec_direct(stmt_a, need_data_text.as_mut_ptr(), -3),
                SQL_NEED_DATA
            );

            let end_before = frames("request end_tran");
            assert_eq!(end_tran(SQL_HANDLE_DBC, dbc_a, SQL_COMMIT), SQL_ERROR);
            assert_eq!(
                diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc_a),
                *b"HY010"
            );
            assert_eq!(frames("request end_tran"), end_before);

            let mut stmt_b: SqlHandle = std::ptr::null_mut();
            assert_eq!(alloc(SQL_HANDLE_STMT, dbc_b, &mut stmt_b), SQL_SUCCESS);
            assert_eq!(exec_customers(stmt_b), SQL_SUCCESS);
            assert_eq!(close_cursor(stmt_b), SQL_SUCCESS);

            assert_eq!(end_tran(SQL_HANDLE_ENV, env, SQL_COMMIT), SQL_ERROR);
            assert_eq!(
                diagnostic_state(*get_diag_rec, SQL_HANDLE_ENV, env),
                *b"HY010"
            );
            assert_eq!(
                diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc_a),
                *b"HY010"
            );
            assert_eq!(frames("request end_tran"), end_before + 1);

            assert_eq!(cancel_handle(SQL_HANDLE_STMT, stmt_a), SQL_SUCCESS);
            assert_eq!(end_tran(SQL_HANDLE_DBC, dbc_a, SQL_COMMIT), SQL_SUCCESS);
            assert_eq!(frames("request end_tran"), end_before + 2);

            assert_eq!(free(SQL_HANDLE_STMT, stmt_a), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_STMT, stmt_b), SQL_SUCCESS);
            assert_eq!(disconnect(dbc_a), SQL_SUCCESS);
            assert_eq!(disconnect(dbc_b), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_DBC, dbc_a), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_DBC, dbc_b), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
        }

        // --- 20. ENV fan-out order, skip set, and no-eligible ---
        {
            let (env, dbc_a) = open_env();
            let mut dbc_b: SqlHandle = std::ptr::null_mut();
            let mut dbc_c: SqlHandle = std::ptr::null_mut();
            let mut dbc_d: SqlHandle = std::ptr::null_mut();
            assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc_b), SQL_SUCCESS);
            assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc_c), SQL_SUCCESS);
            assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc_d), SQL_SUCCESS);
            assert_eq!(connect_mock(dbc_a), SQL_SUCCESS);
            assert_eq!(connect_mock(dbc_b), SQL_SUCCESS);
            assert_eq!(connect_mock(dbc_c), SQL_SUCCESS);
            assert_eq!(set_off(dbc_a), SQL_SUCCESS);
            assert_eq!(set_off(dbc_b), SQL_SUCCESS);

            let mut stmt_a: SqlHandle = std::ptr::null_mut();
            let mut stmt_b: SqlHandle = std::ptr::null_mut();
            assert_eq!(alloc(SQL_HANDLE_STMT, dbc_a, &mut stmt_a), SQL_SUCCESS);
            assert_eq!(alloc(SQL_HANDLE_STMT, dbc_b, &mut stmt_b), SQL_SUCCESS);
            assert_eq!(exec_customers(stmt_a), SQL_SUCCESS);
            assert_eq!(close_cursor(stmt_a), SQL_SUCCESS);
            assert_eq!(exec_customers(stmt_b), SQL_SUCCESS);
            assert_eq!(close_cursor(stmt_b), SQL_SUCCESS);

            let end_before = frames("request end_tran");
            assert_eq!(end_tran(SQL_HANDLE_ENV, env, SQL_COMMIT), SQL_SUCCESS);
            assert_eq!(frames("request end_tran"), end_before + 2);
            assert_eq!(
                diagnostic_return(*get_diag_rec, SQL_HANDLE_ENV, env),
                SQL_NO_DATA
            );

            assert_eq!(free(SQL_HANDLE_STMT, stmt_a), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_STMT, stmt_b), SQL_SUCCESS);
            assert_eq!(disconnect(dbc_a), SQL_SUCCESS);
            assert_eq!(disconnect(dbc_b), SQL_SUCCESS);
            assert_eq!(disconnect(dbc_c), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_DBC, dbc_d), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_DBC, dbc_c), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_DBC, dbc_b), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_DBC, dbc_a), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
        }
        {
            let (env, dbc) = open_env();
            assert_eq!(connect_mock(dbc), SQL_SUCCESS);
            let end_before = frames("request end_tran");
            assert_eq!(end_tran(SQL_HANDLE_ENV, env, SQL_COMMIT), SQL_SUCCESS);
            assert_eq!(frames("request end_tran"), end_before);
            assert_eq!(
                diagnostic_return(*get_diag_rec, SQL_HANDLE_ENV, env),
                SQL_NO_DATA
            );
            assert_eq!(disconnect(dbc), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
        }

        // --- 21. ENV failure reply (all eligible fail; each DBC keeps its diagnostic) ---
        {
            env_guard.set("MOCK_SIDECAR_MODE", "end-tran-fail");
            env_guard.set("MOCK_SIDECAR_SQLSTATE", "40001");
            env_guard.set("MOCK_SIDECAR_MESSAGE", "transaction conflict");
            let (env, dbc_a) = open_env();
            let mut dbc_b: SqlHandle = std::ptr::null_mut();
            assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc_b), SQL_SUCCESS);
            assert_eq!(connect_mock(dbc_a), SQL_SUCCESS);
            assert_eq!(connect_mock(dbc_b), SQL_SUCCESS);
            assert_eq!(set_off(dbc_a), SQL_SUCCESS);
            assert_eq!(set_off(dbc_b), SQL_SUCCESS);
            let mut stmt_a: SqlHandle = std::ptr::null_mut();
            let mut stmt_b: SqlHandle = std::ptr::null_mut();
            assert_eq!(alloc(SQL_HANDLE_STMT, dbc_a, &mut stmt_a), SQL_SUCCESS);
            assert_eq!(alloc(SQL_HANDLE_STMT, dbc_b, &mut stmt_b), SQL_SUCCESS);
            assert_eq!(exec_customers(stmt_a), SQL_SUCCESS);
            assert_eq!(close_cursor(stmt_a), SQL_SUCCESS);
            assert_eq!(exec_customers(stmt_b), SQL_SUCCESS);
            assert_eq!(close_cursor(stmt_b), SQL_SUCCESS);

            let end_before = frames("request end_tran");
            assert_eq!(end_tran(SQL_HANDLE_ENV, env, SQL_COMMIT), SQL_ERROR);
            assert_eq!(
                diagnostic_state(*get_diag_rec, SQL_HANDLE_ENV, env),
                *b"40001"
            );
            assert_eq!(
                diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc_a),
                *b"40001"
            );
            assert_eq!(
                diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc_b),
                *b"40001"
            );
            assert_eq!(frames("request end_tran"), end_before + 2);

            assert_eq!(disconnect(dbc_a), SQL_ERROR);
            assert_eq!(
                diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc_a),
                *b"25000"
            );
            assert_eq!(disconnect(dbc_b), SQL_ERROR);
            assert_eq!(
                diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc_b),
                *b"25000"
            );

            assert_eq!(free(SQL_HANDLE_STMT, stmt_a), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_STMT, stmt_b), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_DBC, dbc_a), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_DBC, dbc_b), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
            env_guard.remove("MOCK_SIDECAR_MODE");
            env_guard.remove("MOCK_SIDECAR_SQLSTATE");
            env_guard.remove("MOCK_SIDECAR_MESSAGE");
        }

        // --- 22. Failure reply mapping (40001, HYC00, empty SQLSTATE -> HY000) ---
        for (sqlstate, completion, expected) in [
            ("40001", SQL_COMMIT, *b"40001"),
            ("HYC00", SQL_ROLLBACK, *b"HYC00"),
            ("", SQL_COMMIT, *b"HY000"),
        ] {
            env_guard.set("MOCK_SIDECAR_MODE", "end-tran-fail");
            env_guard.set("MOCK_SIDECAR_SQLSTATE", sqlstate);
            env_guard.set("MOCK_SIDECAR_MESSAGE", "transaction conflict");
            let (env, dbc) = open_env();
            assert_eq!(connect_mock(dbc), SQL_SUCCESS);
            assert_eq!(set_off(dbc), SQL_SUCCESS);
            let mut stmt: SqlHandle = std::ptr::null_mut();
            assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);
            assert_eq!(exec_customers(stmt), SQL_SUCCESS);
            assert_eq!(close_cursor(stmt), SQL_SUCCESS);
            assert_eq!(end_tran(SQL_HANDLE_DBC, dbc, completion), SQL_ERROR);
            assert_eq!(
                diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
                expected,
                "SQLSTATE {sqlstate:?}"
            );
            if sqlstate == "40001" {
                let message = diagnostic_message(*get_diag_rec, SQL_HANDLE_DBC, dbc);
                assert!(
                    message
                        .windows(b"transaction conflict".len())
                        .any(|window| window == b"transaction conflict"),
                    "message: {:?}",
                    String::from_utf8_lossy(&message)
                );
            }
            if !sqlstate.is_empty() {
                assert_eq!(disconnect(dbc), SQL_ERROR);
                assert_eq!(
                    diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
                    *b"25000"
                );
            }
            assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
        }
        env_guard.remove("MOCK_SIDECAR_MODE");
        env_guard.remove("MOCK_SIDECAR_SQLSTATE");
        env_guard.remove("MOCK_SIDECAR_MESSAGE");

        // --- 23. NO_DATA and unexpected reply -> HY000, session usable ---
        for (name, value) in [
            ("MOCK_SIDECAR_END_TRAN_NO_DATA", "1"),
            ("MOCK_SIDECAR_END_TRAN_UNEXPECTED", "1"),
        ] {
            env_guard.set(name, value);
            let (env, dbc) = open_env();
            assert_eq!(connect_mock(dbc), SQL_SUCCESS);
            assert_eq!(set_off(dbc), SQL_SUCCESS);
            let mut stmt: SqlHandle = std::ptr::null_mut();
            assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);
            assert_eq!(exec_customers(stmt), SQL_SUCCESS);
            assert_eq!(close_cursor(stmt), SQL_SUCCESS);
            assert_eq!(end_tran(SQL_HANDLE_DBC, dbc, SQL_COMMIT), SQL_ERROR);
            assert_eq!(
                diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
                *b"HY000",
                "{name}"
            );
            assert_eq!(get_dbms_name(dbc), SQL_SUCCESS, "{name}: session usable");
            assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
            env_guard.remove(name);
        }

        // --- 24. Timeout HYT01, session usable ---
        {
            env_guard.set("MOCK_SIDECAR_MODE", "hang-end-tran");
            let (env, dbc) = open_env();
            assert_eq!(connect_mock(dbc), SQL_SUCCESS);
            assert_eq!(
                set_connect_attr(
                    dbc,
                    SQL_ATTR_CONNECTION_TIMEOUT,
                    std::ptr::dangling_mut::<c_void>(),
                    0
                ),
                SQL_SUCCESS
            );
            assert_eq!(set_off(dbc), SQL_SUCCESS);
            let mut stmt: SqlHandle = std::ptr::null_mut();
            assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);
            assert_eq!(exec_customers(stmt), SQL_SUCCESS);
            assert_eq!(close_cursor(stmt), SQL_SUCCESS);
            let released_before = report_count(&report, "hold released end_tran");
            assert_eq!(end_tran(SQL_HANDLE_DBC, dbc, SQL_COMMIT), SQL_ERROR);
            assert_eq!(
                diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
                *b"HYT01"
            );
            wait_for_report_count(
                &report,
                "hold released end_tran",
                released_before + 1,
                Duration::from_secs(10),
            );
            assert_eq!(get_dbms_name(dbc), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
            env_guard.remove("MOCK_SIDECAR_MODE");
        }

        // --- 25. Cancel HY008, mirror unchanged ---
        {
            env_guard.set("MOCK_SIDECAR_MODE", "cancel-end-tran");
            let (env, dbc) = open_env();
            assert_eq!(connect_mock(dbc), SQL_SUCCESS);
            assert_eq!(set_off(dbc), SQL_SUCCESS);
            let mut stmt: SqlHandle = std::ptr::null_mut();
            assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);
            assert_eq!(exec_customers(stmt), SQL_SUCCESS);
            assert_eq!(close_cursor(stmt), SQL_SUCCESS);

            let end_before = frames("request end_tran");
            let released_before = report_count(&report, "hold released end_tran");
            let end_tran_fn = *end_tran;
            let dbc_token = dbc as usize;
            let handle = std::thread::spawn(move || {
                end_tran_fn(SQL_HANDLE_DBC, dbc_token as SqlHandle, SQL_COMMIT)
            });
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
            while frames("request end_tran") == end_before {
                assert!(
                    std::time::Instant::now() < deadline,
                    "the end_tran request never reached the mock"
                );
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            assert_eq!(cancel_handle(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
            assert_eq!(handle.join().expect("end_tran thread"), SQL_ERROR);
            assert_eq!(
                diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
                *b"HY008"
            );
            wait_for_report_count(
                &report,
                "hold released end_tran",
                released_before + 1,
                Duration::from_secs(10),
            );
            assert_eq!(
                get_autocommit(dbc),
                (SQL_SUCCESS, SQL_AUTOCOMMIT_OFF as u32)
            );
            assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
            env_guard.remove("MOCK_SIDECAR_MODE");
        }
        {
            env_guard.set("MOCK_SIDECAR_MODE", "end-tran-fail");
            env_guard.set("MOCK_SIDECAR_SQLSTATE", "HY008");
            let (env, dbc) = open_env();
            assert_eq!(connect_mock(dbc), SQL_SUCCESS);
            assert_eq!(set_off(dbc), SQL_SUCCESS);
            let mut stmt: SqlHandle = std::ptr::null_mut();
            assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);
            assert_eq!(exec_customers(stmt), SQL_SUCCESS);
            assert_eq!(close_cursor(stmt), SQL_SUCCESS);
            assert_eq!(end_tran(SQL_HANDLE_DBC, dbc, SQL_COMMIT), SQL_ERROR);
            assert_eq!(
                diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
                *b"HY008"
            );
            assert_eq!(
                get_autocommit(dbc),
                (SQL_SUCCESS, SQL_AUTOCOMMIT_OFF as u32)
            );
            assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
            env_guard.remove("MOCK_SIDECAR_MODE");
            env_guard.remove("MOCK_SIDECAR_SQLSTATE");
        }

        // --- 26. Transport failure 08007, sidecar shut down ---
        {
            env_guard.set("MOCK_SIDECAR_MODE", "die-after-execute");
            let (env, dbc) = open_env();
            assert_eq!(connect_mock(dbc), SQL_SUCCESS);
            assert_eq!(set_off(dbc), SQL_SUCCESS);
            let mut stmt: SqlHandle = std::ptr::null_mut();
            assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);
            let mut prepared =
                b"select customer_id, name from customers order by customer_id\0".to_vec();
            assert_eq!(prepare(stmt, prepared.as_mut_ptr(), -3), SQL_SUCCESS);
            assert_eq!(execute(stmt), SQL_SUCCESS);
            assert_eq!(end_tran(SQL_HANDLE_DBC, dbc, SQL_COMMIT), SQL_ERROR);
            assert_eq!(
                diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
                *b"08007"
            );
            assert_eq!(get_dbms_name(dbc), SQL_ERROR);
            assert_eq!(
                diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
                *b"08S01"
            );
            assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
            env_guard.remove("MOCK_SIDECAR_MODE");
        }

        drop(_txn_config);

        // --- 27 (host-only). Config-failed ENV skips the gate; existing 08S01 ---
        {
            let _failed_config = DriverConfigFixture::unusable();
            let (env, dbc) = config_failed_handles(*alloc, *set_env_attr);
            assert_eq!(
                set_connect_attr(
                    dbc,
                    SQL_ATTR_AUTOCOMMIT,
                    SQL_AUTOCOMMIT_OFF as *mut c_void,
                    0,
                ),
                SQL_ERROR
            );
            assert_eq!(
                diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
                *b"08S01"
            );
            assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
        }

        let _default_config = mock_config_at(&mock);
        env_guard.remove("MOCK_SIDECAR_TRANSACTIONS");

        // --- 27. SQL_TC_NONE host gate (default mock) ---
        {
            let (env, dbc) = open_env();
            assert_eq!(connect_mock(dbc), SQL_SUCCESS);
            assert_eq!(
                get_info_u16(dbc, SQL_TXN_CAPABLE),
                (SQL_SUCCESS, SQL_TC_NONE, 2)
            );
            let set_before = frames("request set_attribute");
            assert_eq!(set_off(dbc), SQL_SUCCESS_WITH_INFO);
            assert_eq!(
                diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
                *b"01S02"
            );
            assert_eq!(frames("request set_attribute"), set_before);
            assert_eq!(get_autocommit(dbc), (SQL_SUCCESS, SQL_AUTOCOMMIT_ON as u32));
            let end_before = frames("request end_tran");
            assert_eq!(end_tran(SQL_HANDLE_DBC, dbc, SQL_COMMIT), SQL_SUCCESS);
            assert_eq!(frames("request end_tran"), end_before);
            assert_eq!(disconnect(dbc), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
        }
        {
            let (env, dbc) = open_env();
            let set_before = frames("request set_attribute");
            assert_eq!(set_off(dbc), SQL_SUCCESS);
            assert_eq!(frames("request set_attribute"), set_before);
            assert_eq!(get_autocommit(dbc), (SQL_SUCCESS, SQL_AUTOCOMMIT_ON as u32));
            assert_eq!(connect_mock(dbc), SQL_SUCCESS);
            assert_eq!(
                frames("request set_attribute"),
                set_before,
                "a recorded autocommit OFF is dropped under SQL_TC_NONE"
            );
            assert_eq!(get_autocommit(dbc), (SQL_SUCCESS, SQL_AUTOCOMMIT_ON as u32));
            assert_eq!(disconnect(dbc), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
        }

        // --- 28. Withheld bit 19 reports SQL_TC_NONE even with bit 23 ---
        {
            env_guard.set("MOCK_SIDECAR_TRANSACTIONS", "1");
            env_guard.set("MOCK_SIDECAR_WITHHOLD_TXN_CAPABLE", "1");
            let (env, dbc) = open_env();
            assert_eq!(connect_mock(dbc), SQL_SUCCESS);
            assert_eq!(
                get_info_u16(dbc, SQL_TXN_CAPABLE),
                (SQL_SUCCESS, SQL_TC_NONE, 2)
            );
            let set_before = frames("request set_attribute");
            assert_eq!(set_off(dbc), SQL_SUCCESS_WITH_INFO);
            assert_eq!(
                diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
                *b"01S02"
            );
            assert_eq!(frames("request set_attribute"), set_before);
            assert_eq!(get_autocommit(dbc), (SQL_SUCCESS, SQL_AUTOCOMMIT_ON as u32));
            let mut stmt: SqlHandle = std::ptr::null_mut();
            assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);
            assert_eq!(exec_customers(stmt), SQL_SUCCESS);
            assert_eq!(close_cursor(stmt), SQL_SUCCESS);
            let end_before = frames("request end_tran");
            assert_eq!(end_tran(SQL_HANDLE_DBC, dbc, SQL_COMMIT), SQL_SUCCESS);
            assert_eq!(frames("request end_tran"), end_before);
            assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
            assert_eq!(disconnect(dbc), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
            env_guard.remove("MOCK_SIDECAR_WITHHOLD_TXN_CAPABLE");
        }

        // --- 29. SQL_TXN_CAPABLE=1 without transaction mode forwards 102 ---
        {
            env_guard.remove("MOCK_SIDECAR_TRANSACTIONS");
            env_guard.set("MOCK_SIDECAR_TXN_CAPABLE", "1");
            let (env, dbc) = open_env();
            assert_eq!(connect_mock(dbc), SQL_SUCCESS);
            assert_eq!(
                get_info_u16(dbc, SQL_TXN_CAPABLE),
                (SQL_SUCCESS, SQL_TC_DML, 2)
            );
            let set_before = frames("request set_attribute");
            assert_eq!(set_off(dbc), SQL_ERROR);
            assert_eq!(
                diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
                *b"HYC00"
            );
            assert_eq!(frames("request set_attribute"), set_before + 1);
            assert_eq!(get_autocommit(dbc), (SQL_SUCCESS, SQL_AUTOCOMMIT_ON as u32));
            let end_before = frames("request end_tran");
            assert_eq!(end_tran(SQL_HANDLE_DBC, dbc, SQL_COMMIT), SQL_SUCCESS);
            assert_eq!(frames("request end_tran"), end_before);
            assert_eq!(disconnect(dbc), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
            env_guard.remove("MOCK_SIDECAR_TXN_CAPABLE");
        }

        // --- 30. Disconnect with an active transaction (25000), other failure 01002, timeout HYT01 ---
        env_guard.set("MOCK_SIDECAR_TRANSACTIONS", "1");
        {
            let (env, dbc) = open_env();
            assert_eq!(connect_mock(dbc), SQL_SUCCESS);
            assert_eq!(set_off(dbc), SQL_SUCCESS);
            let mut stmt: SqlHandle = std::ptr::null_mut();
            assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);
            assert_eq!(exec_customers(stmt), SQL_SUCCESS);
            assert_eq!(disconnect(dbc), SQL_ERROR);
            assert_eq!(
                diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
                *b"25000"
            );
            let message = diagnostic_message(*get_diag_rec, SQL_HANDLE_DBC, dbc);
            assert!(
                message
                    .windows(b"incomplete transaction".len())
                    .any(|window| window == b"incomplete transaction"),
                "message: {:?}",
                String::from_utf8_lossy(&message)
            );
            assert_eq!(
                get_autocommit(dbc),
                (SQL_SUCCESS, SQL_AUTOCOMMIT_OFF as u32)
            );
            assert_eq!(close_cursor(stmt), SQL_SUCCESS);
            assert_eq!(disconnect(dbc), SQL_ERROR);
            assert_eq!(
                diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
                *b"25000"
            );
            assert_eq!(end_tran(SQL_HANDLE_DBC, dbc, SQL_COMMIT), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
            assert_eq!(disconnect(dbc), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
        }
        {
            let (env, dbc) = open_env();
            assert_eq!(connect_mock(dbc), SQL_SUCCESS);
            assert_eq!(set_off(dbc), SQL_SUCCESS);
            let mut stmt: SqlHandle = std::ptr::null_mut();
            assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);
            assert_eq!(exec_customers(stmt), SQL_SUCCESS);
            assert_eq!(close_cursor(stmt), SQL_SUCCESS);
            assert_eq!(disconnect(dbc), SQL_ERROR);
            assert_eq!(
                diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
                *b"25000"
            );
            assert_eq!(end_tran(SQL_HANDLE_DBC, dbc, SQL_ROLLBACK), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
            assert_eq!(disconnect(dbc), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
        }
        {
            let (env, dbc) = open_env();
            assert_eq!(connect_mock(dbc), SQL_SUCCESS);
            assert_eq!(set_off(dbc), SQL_SUCCESS);
            let mut stmt: SqlHandle = std::ptr::null_mut();
            assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);
            assert_eq!(exec_customers(stmt), SQL_SUCCESS);
            assert_eq!(close_cursor(stmt), SQL_SUCCESS);
            assert_eq!(
                set_connect_attr(
                    dbc,
                    SQL_ATTR_AUTOCOMMIT,
                    SQL_AUTOCOMMIT_ON as *mut c_void,
                    0,
                ),
                SQL_SUCCESS
            );
            assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
            assert_eq!(disconnect(dbc), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
        }
        {
            let (env, dbc) = open_env();
            assert_eq!(connect_mock(dbc), SQL_SUCCESS);
            assert_eq!(set_off(dbc), SQL_SUCCESS);
            assert_eq!(disconnect(dbc), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
        }
        {
            env_guard.set("MOCK_SIDECAR_MODE", "disconnect-fail");
            let (env, dbc) = open_env();
            assert_eq!(connect_mock(dbc), SQL_SUCCESS);
            assert_eq!(set_off(dbc), SQL_SUCCESS);
            let mut stmt: SqlHandle = std::ptr::null_mut();
            assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);
            assert_eq!(exec_customers(stmt), SQL_SUCCESS);
            assert_eq!(close_cursor(stmt), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
            assert_eq!(disconnect(dbc), SQL_SUCCESS_WITH_INFO);
            assert_eq!(
                diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
                *b"01002"
            );
            assert_eq!(end_tran(SQL_HANDLE_DBC, dbc, SQL_COMMIT), SQL_ERROR);
            assert_eq!(
                diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
                *b"08003"
            );
            assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
            env_guard.remove("MOCK_SIDECAR_MODE");
        }
        {
            env_guard.set("MOCK_SIDECAR_MODE", "hang-disconnect");
            let (env, dbc) = open_env();
            assert_eq!(connect_mock(dbc), SQL_SUCCESS);
            assert_eq!(set_off(dbc), SQL_SUCCESS);
            assert_eq!(
                set_connect_attr(
                    dbc,
                    SQL_ATTR_CONNECTION_TIMEOUT,
                    std::ptr::dangling_mut::<c_void>(),
                    0
                ),
                SQL_SUCCESS
            );
            let released_before = report_count(&report, "hold released disconnect");
            assert_eq!(disconnect(dbc), SQL_ERROR);
            assert_eq!(
                diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
                *b"HYT01"
            );
            wait_for_report_count(
                &report,
                "hold released disconnect",
                released_before + 1,
                Duration::from_secs(10),
            );
            assert_eq!(
                set_connect_attr(dbc, SQL_ATTR_CONNECTION_TIMEOUT, 10usize as *mut c_void, 0),
                SQL_SUCCESS
            );
            assert_eq!(disconnect(dbc), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
            env_guard.remove("MOCK_SIDECAR_MODE");
        }
    }
}

#[test]
fn get_functions_through_the_dll() {
    let _config = mock_config();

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
    let get_functions: Symbol<'_, GetFunctionsFn> =
        unsafe { library.get(b"SQLGetFunctions\0") }.expect("SQLGetFunctions");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut supported: u16 = 0;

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

        // Individual selector: SQLFetch, SQLCancel, and SQLCancelHandle are
        // exported; SQLBulkOperations is exported too.
        assert_eq!(
            get_functions(dbc, SQL_API_SQLFETCH, &mut supported),
            SQL_SUCCESS
        );
        assert_eq!(supported, SQL_TRUE);
        assert_eq!(
            get_functions(dbc, SQL_API_SQLFETCHSCROLL, &mut supported),
            SQL_SUCCESS
        );
        assert_eq!(supported, SQL_TRUE);
        assert_eq!(
            get_functions(dbc, SQL_API_SQLCANCEL, &mut supported),
            SQL_SUCCESS
        );
        assert_eq!(supported, SQL_TRUE);
        assert_eq!(
            get_functions(dbc, SQL_API_SQLCANCELHANDLE, &mut supported),
            SQL_SUCCESS
        );
        assert_eq!(supported, SQL_TRUE);
        assert_eq!(
            get_functions(dbc, SQL_API_SQLCOMPLETEASYNC, &mut supported),
            SQL_SUCCESS
        );
        assert_eq!(supported, SQL_TRUE);
        assert_eq!(
            get_functions(dbc, SQL_API_SQLSETCURSORNAME, &mut supported),
            SQL_SUCCESS
        );
        assert_eq!(supported, SQL_TRUE);
        assert_eq!(
            get_functions(dbc, SQL_API_SQLGETCURSORNAME, &mut supported),
            SQL_SUCCESS
        );
        assert_eq!(supported, SQL_TRUE);
        assert_eq!(get_functions(dbc, 24, &mut supported), SQL_SUCCESS);
        assert_eq!(supported, SQL_TRUE);

        // An undefined id is HY095.
        assert_eq!(get_functions(dbc, 9999, &mut supported), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"HY095"
        );

        // The ODBC3 bitmap reports the exported and DM-implemented functions.
        let mut bitmap = vec![0u16; SQL_API_ODBC3_ALL_FUNCTIONS_SIZE];
        assert_eq!(
            get_functions(dbc, SQL_API_ODBC3_ALL_FUNCTIONS, bitmap.as_mut_ptr()),
            SQL_SUCCESS
        );
        assert!(sql_func_exists(&bitmap, SQL_API_SQLFETCH));
        assert!(sql_func_exists(&bitmap, SQL_API_SQLGETFUNCTIONS));
        assert!(sql_func_exists(&bitmap, SQL_API_SQLDRIVERS));
        assert!(sql_func_exists(&bitmap, SQL_API_SQLCANCEL));
        assert!(sql_func_exists(&bitmap, SQL_API_SQLCANCELHANDLE));
        assert!(sql_func_exists(&bitmap, SQL_API_SQLCOMPLETEASYNC));

        // The ODBC2 array is indexed directly by the function id.
        let mut array = vec![0u16; SQL_API_ALL_FUNCTIONS_SIZE];
        assert_eq!(
            get_functions(dbc, SQL_API_ALL_FUNCTIONS, array.as_mut_ptr()),
            SQL_SUCCESS
        );
        assert_eq!(array[usize::from(SQL_API_SQLFETCH)], SQL_TRUE);
        assert_eq!(array[usize::from(SQL_API_SQLGETFUNCTIONS)], SQL_TRUE);
        assert_eq!(array[usize::from(SQL_API_SQLDRIVERS)], SQL_TRUE);
        assert_eq!(array[24], SQL_TRUE); // SQL_API_SQLBULKOPERATIONS

        // A null handle is invalid; a null output pointer is guarded.
        assert_eq!(
            get_functions(std::ptr::null_mut(), SQL_API_SQLFETCH, &mut supported),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            get_functions(dbc, SQL_API_SQLFETCH, std::ptr::null_mut()),
            SQL_SUCCESS
        );

        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

/// `SQLGetFunctions` through the real DLL with the mock sidecar advertising
/// unimplemented functions: the override applies to sidecar-backed ids in all
/// three selectors, while a listed host-local id and an unknown name change
/// nothing.
#[test]
fn get_functions_sidecar_unimplemented_override_through_the_dll() {
    let mock = mock_path();

    // Set before ENV allocation: the mock sidecar reads the list at handshake.
    let env_guard = EnvGuard::new();
    env_guard.set(
        "MOCK_SIDECAR_UNIMPLEMENTED_FUNCTIONS",
        "SQLColumns,SQLGetTypeInfo,SQLGetConnectAttr,SQLBulkOperations,SQLFetch,SQLNotAFunction",
    );

    let _config = mock_config_at(&mock);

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
    let get_functions: Symbol<'_, GetFunctionsFn> =
        unsafe { library.get(b"SQLGetFunctions\0") }.expect("SQLGetFunctions");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut supported: u16 = 0;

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

        // Sidecar-backed ids listed by the sidecar answer SQL_FALSE.
        for function_id in [
            SQL_API_SQLCOLUMNS,
            SQL_API_SQLGETTYPEINFO,
            SQL_API_SQLGETCONNECTATTR,
            24, // SQL_API_SQLBULKOPERATIONS
        ] {
            assert_eq!(get_functions(dbc, function_id, &mut supported), SQL_SUCCESS);
            assert_eq!(supported, SQL_FALSE, "function {function_id}");
        }

        // A listed host-local id stays SQL_TRUE; an unknown name changes
        // nothing, so unlisted sidecar-backed ids stay SQL_TRUE too.
        for function_id in [
            SQL_API_SQLFETCH,
            SQL_API_SQLGETFUNCTIONS,
            SQL_API_SQLTABLES,
            SQL_API_SQLPREPARE,
        ] {
            assert_eq!(get_functions(dbc, function_id, &mut supported), SQL_SUCCESS);
            assert_eq!(supported, SQL_TRUE, "function {function_id}");
        }

        // The ODBC3 bitmap clears the overridden bits and keeps the rest.
        let mut bitmap = vec![0u16; SQL_API_ODBC3_ALL_FUNCTIONS_SIZE];
        assert_eq!(
            get_functions(dbc, SQL_API_ODBC3_ALL_FUNCTIONS, bitmap.as_mut_ptr()),
            SQL_SUCCESS
        );
        for function_id in [
            SQL_API_SQLCOLUMNS,
            SQL_API_SQLGETTYPEINFO,
            SQL_API_SQLGETCONNECTATTR,
            24, // SQL_API_SQLBULKOPERATIONS
        ] {
            assert!(
                !sql_func_exists(&bitmap, function_id),
                "bit {function_id} must be clear"
            );
        }
        for function_id in [
            SQL_API_SQLFETCH,
            SQL_API_SQLGETFUNCTIONS,
            SQL_API_SQLTABLES,
            SQL_API_SQLPREPARE,
        ] {
            assert!(
                sql_func_exists(&bitmap, function_id),
                "bit {function_id} must be set"
            );
        }

        // The ODBC2 array clears the overridden ids below 100.
        let mut array = vec![0u16; SQL_API_ALL_FUNCTIONS_SIZE];
        assert_eq!(
            get_functions(dbc, SQL_API_ALL_FUNCTIONS, array.as_mut_ptr()),
            SQL_SUCCESS
        );
        assert_eq!(array[usize::from(SQL_API_SQLCOLUMNS)], SQL_FALSE);
        assert_eq!(array[usize::from(SQL_API_SQLGETTYPEINFO)], SQL_FALSE);
        assert_eq!(array[24], SQL_FALSE); // SQL_API_SQLBULKOPERATIONS
        assert_eq!(array[usize::from(SQL_API_SQLFETCH)], SQL_TRUE);
        assert_eq!(array[usize::from(SQL_API_SQLGETFUNCTIONS)], SQL_TRUE);
        assert_eq!(array[usize::from(SQL_API_SQLTABLES)], SQL_TRUE);
        assert_eq!(array[usize::from(SQL_API_SQLPREPARE)], SQL_TRUE);

        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

/// `SQLGetTypeInfo` (47) is overridden only when the sidecar advertises
/// `supports_type_info`; with the capability withheld the host-local fallback
/// keeps it `SQL_TRUE` even when the sidecar lists it.
#[test]
fn get_functions_type_info_gate_through_the_dll() {
    let mock = mock_path();

    // Set before ENV allocation: the mock sidecar reads both at handshake.
    let env_guard = EnvGuard::new();
    env_guard.set("MOCK_SIDECAR_TYPE_INFO", "0");
    env_guard.set(
        "MOCK_SIDECAR_UNIMPLEMENTED_FUNCTIONS",
        "SQLGetTypeInfo,SQLColumns",
    );

    let _config = mock_config_at(&mock);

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
    let get_functions: Symbol<'_, GetFunctionsFn> =
        unsafe { library.get(b"SQLGetFunctions\0") }.expect("SQLGetFunctions");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut supported: u16 = 0;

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

        // The withheld capability keeps SQLGetTypeInfo host-local and TRUE;
        // the always-sidecar-backed SQLColumns is still overridden.
        assert_eq!(
            get_functions(dbc, SQL_API_SQLGETTYPEINFO, &mut supported),
            SQL_SUCCESS
        );
        assert_eq!(supported, SQL_TRUE);
        assert_eq!(
            get_functions(dbc, SQL_API_SQLCOLUMNS, &mut supported),
            SQL_SUCCESS
        );
        assert_eq!(supported, SQL_FALSE);

        let mut bitmap = vec![0u16; SQL_API_ODBC3_ALL_FUNCTIONS_SIZE];
        assert_eq!(
            get_functions(dbc, SQL_API_ODBC3_ALL_FUNCTIONS, bitmap.as_mut_ptr()),
            SQL_SUCCESS
        );
        assert!(sql_func_exists(&bitmap, SQL_API_SQLGETTYPEINFO));
        assert!(!sql_func_exists(&bitmap, SQL_API_SQLCOLUMNS));

        let mut array = vec![0u16; SQL_API_ALL_FUNCTIONS_SIZE];
        assert_eq!(
            get_functions(dbc, SQL_API_ALL_FUNCTIONS, array.as_mut_ptr()),
            SQL_SUCCESS
        );
        assert_eq!(array[usize::from(SQL_API_SQLGETTYPEINFO)], SQL_TRUE);
        assert_eq!(array[usize::from(SQL_API_SQLCOLUMNS)], SQL_FALSE);

        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

#[test]
fn get_info_through_the_dll() {
    let _config = mock_config();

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
    let get_info: Symbol<'_, GetInfoFn> =
        unsafe { library.get(b"SQLGetInfo\0") }.expect("SQLGetInfo");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut name = [0u8; 64];
    let mut numeric = [0u8; 8];
    let mut length: i16 = -1;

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

        // Host-owned values are available on an allocated-but-unconnected DBC
        // (the DM classification probe); forwarded values still require a
        // connection. SQL_ODBC_VER alone is also answerable after a later
        // disconnect.
        assert_eq!(
            get_info(
                dbc,
                6,
                name.as_mut_ptr().cast(),
                name.len() as i16,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(length, 13);
        assert_eq!(&name[..13], b"flex_odbc.dll");

        // SQL_ODBC_VER (InfoType 10) is the sole value answerable without an
        // open connection; the driver returns the empty-string default, not a
        // synthesized Driver Manager version.
        assert_eq!(
            get_info(
                dbc,
                10,
                name.as_mut_ptr().cast(),
                name.len() as i16,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(length, 0);
        assert_eq!(name[0], 0);

        assert_eq!(
            get_info(
                dbc,
                17,
                name.as_mut_ptr().cast(),
                name.len() as i16,
                &mut length,
            ),
            SQL_ERROR
        );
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

        // SQL_DRIVER_NAME is the DLL name with an ANSI byte length.
        assert_eq!(
            get_info(
                dbc,
                6,
                name.as_mut_ptr().cast(),
                name.len() as i16,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(length, 13);
        assert_eq!(&name[..13], b"flex_odbc.dll");
        assert_eq!(name[13], 0);

        // SQL_MAX_CONCURRENT_ACTIVITIES (InfoType 1) is a SQLUSMALLINT;
        // BufferLength is ignored.
        assert_eq!(
            get_info(dbc, 1, numeric.as_mut_ptr().cast(), 0, &mut length),
            SQL_SUCCESS
        );
        assert_eq!(length, 2);
        assert_eq!(&numeric[..2], &1u16.to_le_bytes());

        // SQL_GETDATA_EXTENSIONS (InfoType 81) is an SQLUINTEGER bitmask:
        // ANY_COLUMN | ANY_ORDER | BLOCK | OUTPUT_PARAMS.
        assert_eq!(
            get_info(dbc, 81, numeric.as_mut_ptr().cast(), 0, &mut length),
            SQL_SUCCESS
        );
        assert_eq!(length, 4);
        assert_eq!(&numeric[..4], &23u32.to_le_bytes());

        // SQL_CONVERT_WCHAR (122), SQL_CONVERT_WLONGVARCHAR (125), and
        // SQL_CONVERT_WVARCHAR (126) are SQLUINTEGER bitmasks ODBC 3.5 defines;
        // as character sources they report the character-source capability
        // mask (0xE3F3FF).
        for info_type in [122u16, 125, 126] {
            assert_eq!(
                get_info(dbc, info_type, numeric.as_mut_ptr().cast(), 0, &mut length),
                SQL_SUCCESS
            );
            assert_eq!(length, 4);
            assert_eq!(&numeric[..4], &14_939_135u32.to_le_bytes());
        }

        // InfoType 180 is ODBC-reserved but undefined in ODBC 3.5 -> HY096.
        assert_eq!(
            get_info(dbc, 180, numeric.as_mut_ptr().cast(), 0, &mut length),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"HY096"
        );

        // SQL_DBMS_NAME is forwarded to the sidecar.
        assert_eq!(
            get_info(
                dbc,
                17,
                name.as_mut_ptr().cast(),
                name.len() as i16,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(length, 20);
        assert_eq!(&name[..20], b"Microsoft SQL Server");

        // Truncation keeps BufferLength - 1 bytes, terminates, and reports
        // 01004 with the untruncated length.
        let mut small = [0u8; 4];
        assert_eq!(
            get_info(
                dbc,
                6,
                small.as_mut_ptr().cast(),
                small.len() as i16,
                &mut length,
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(length, 13);
        assert_eq!(&small, b"fle\0");
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"01004"
        );

        // A null InfoValuePtr and a zero-length buffer both report the length
        // without writing text.
        assert_eq!(
            get_info(dbc, 6, std::ptr::null_mut(), name.len() as i16, &mut length),
            SQL_SUCCESS
        );
        assert_eq!(length, 13);
        assert_eq!(
            get_info(dbc, 6, name.as_mut_ptr().cast(), 0, &mut length,),
            SQL_SUCCESS
        );
        assert_eq!(length, 13);

        // Unimplemented information types are HYC00; a negative buffer length
        // is HY090.
        assert_eq!(
            get_info(
                dbc,
                9999,
                name.as_mut_ptr().cast(),
                name.len() as i16,
                &mut length,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"HYC00"
        );
        assert_eq!(
            get_info(dbc, 6, name.as_mut_ptr().cast(), -1, &mut length),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"HY090"
        );

        // Disconnecting makes the other host-owned values 08003, but
        // SQL_ODBC_VER still succeeds with the empty-string default.
        assert_eq!(
            {
                let disconnect: Symbol<'_, DisconnectFn> =
                    library.get(b"SQLDisconnect\0").expect("SQLDisconnect");
                disconnect(dbc)
            },
            SQL_SUCCESS
        );
        assert_eq!(
            get_info(
                dbc,
                6,
                name.as_mut_ptr().cast(),
                name.len() as i16,
                &mut length,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"08003"
        );
        assert_eq!(
            get_info(
                dbc,
                77,
                name.as_mut_ptr().cast(),
                name.len() as i16,
                &mut length,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"08003"
        );

        assert_eq!(
            get_info(
                dbc,
                10,
                name.as_mut_ptr().cast(),
                name.len() as i16,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(length, 0);
        assert_eq!(name[0], 0);

        // A null connection handle is invalid.
        assert_eq!(
            get_info(
                std::ptr::null_mut(),
                6,
                name.as_mut_ptr().cast(),
                name.len() as i16,
                &mut length,
            ),
            SQL_INVALID_HANDLE
        );

        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

/// `SQLGetInfoW` through the real DLL: UTF-16LE character values with a
/// byte-counted, even `BufferLength`, ANSI-ABI numeric values, truncation with
/// a posted `01004`, and the wide-only `HY090` even rule.
#[test]
fn get_info_w_through_the_dll() {
    let _config = mock_config();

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
    let get_info_w: Symbol<'_, GetInfoFn> =
        unsafe { library.get(b"SQLGetInfoW\0") }.expect("SQLGetInfoW");
    let get_info: Symbol<'_, GetInfoFn> =
        unsafe { library.get(b"SQLGetInfo\0") }.expect("SQLGetInfo");

    // The first diagnostic record's SQLSTATE, or the raw return code when
    // there is no record (`SQL_NO_DATA`).
    let diag_return = |handle: SqlHandle| -> SqlReturn {
        let mut state = [0u8; 6];
        let mut native_error = 0i32;
        let mut message = [0u8; 64];
        let mut diag_length: i16 = 0;
        // SAFETY: buffers are sized for the call.
        unsafe {
            get_diag_rec(
                SQL_HANDLE_DBC,
                handle,
                1,
                state.as_mut_ptr(),
                &mut native_error,
                message.as_mut_ptr(),
                message.len() as i16,
                &mut diag_length,
            )
        }
    };

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut buf = [0xABCDu16; 32];
    let mut length: i16 = -7;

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

        // 1. Host-owned values are available on an allocated-but-unconnected
        // DBC (the DM classification probe); forwarded values still require a
        // connection. SQL_ODBC_VER alone is also answerable after a later
        // disconnect.
        assert_eq!(
            get_info_w(
                dbc,
                6,
                buf.as_mut_ptr().cast(),
                (buf.len() * 2) as i16,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(length, 26);
        assert_eq!(&buf[..14], wide("flex_odbc.dll").as_slice());
        assert_eq!(buf[14], 0xABCD);

        // SQL_ODBC_VER (InfoType 10) succeeds without a connection and writes
        // the empty-string default: only the NUL unit and a zero length.
        buf = [0xABCDu16; 32];
        length = -7;
        assert_eq!(
            get_info_w(
                dbc,
                10,
                buf.as_mut_ptr().cast(),
                (buf.len() * 2) as i16,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(length, 0);
        assert_eq!(buf[0], 0);
        assert_eq!(buf[1], 0xABCD);

        buf = [0xABCDu16; 32];
        length = -7;
        assert_eq!(
            get_info_w(
                dbc,
                17,
                buf.as_mut_ptr().cast(),
                (buf.len() * 2) as i16,
                &mut length,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"08003"
        );
        assert!(buf.iter().all(|&unit| unit == 0xABCD));
        assert_eq!(length, -7);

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

        // 2. SQL_DRIVER_NAME is UTF-16LE and reports a 26-byte length.
        buf = [0xABCDu16; 32];
        assert_eq!(
            get_info_w(
                dbc,
                6,
                buf.as_mut_ptr().cast(),
                (buf.len() * 2) as i16,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(length, 26);
        assert_eq!(&buf[..14], wide("flex_odbc.dll").as_slice());
        assert_eq!(buf[14], 0xABCD);

        // 3. The other host strings widen one byte per unit.
        assert_eq!(
            get_info_w(
                dbc,
                7,
                buf.as_mut_ptr().cast(),
                (buf.len() * 2) as i16,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(length, 20);
        assert_eq!(&buf[..11], wide("00.01.0001").as_slice());

        assert_eq!(
            get_info_w(
                dbc,
                77,
                buf.as_mut_ptr().cast(),
                (buf.len() * 2) as i16,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(length, 10);
        assert_eq!(&buf[..6], wide("03.50").as_slice());

        // 4. SQL_DBMS_NAME/VER are forwarded to the sidecar.
        assert_eq!(
            get_info_w(
                dbc,
                17,
                buf.as_mut_ptr().cast(),
                (buf.len() * 2) as i16,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(length, 40);
        assert_eq!(&buf[..21], wide("Microsoft SQL Server").as_slice());

        assert_eq!(
            get_info_w(
                dbc,
                18,
                buf.as_mut_ptr().cast(),
                (buf.len() * 2) as i16,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(length, 20);
        assert_eq!(&buf[..11], wide("16.00.4245").as_slice());

        // 5. SQLUSMALLINT, and its ODBC 2.0 alias (the same ABI value), keep
        // the ANSI width and ignore BufferLength.
        let mut small_value: u16 = 0;
        let small_ptr = (&mut small_value as *mut u16).cast::<c_void>();
        assert_eq!(get_info_w(dbc, 1, small_ptr, 0, &mut length), SQL_SUCCESS);
        assert_eq!(small_value, 1);
        assert_eq!(length, 2);
        small_value = 0;
        assert_eq!(get_info_w(dbc, 1, small_ptr, 0, &mut length), SQL_SUCCESS);
        assert_eq!(small_value, 1);
        assert_eq!(length, 2);

        // 6. SQLUINTEGER bitmask.
        let mut uint_value: u32 = 0;
        let uint_ptr = (&mut uint_value as *mut u32).cast::<c_void>();
        assert_eq!(get_info_w(dbc, 81, uint_ptr, 0, &mut length), SQL_SUCCESS);
        assert_eq!(uint_value, 23);
        assert_eq!(length, 4);

        // A representative numeric capability value (`SQL_STRING_FUNCTIONS`)
        // keeps the ANSI numeric ABI.
        assert_eq!(get_info_w(dbc, 50, uint_ptr, 0, &mut length), SQL_SUCCESS);
        assert_eq!(uint_value, 6_225);
        assert_eq!(length, 4);

        // A representative character capability value (`SQL_CATALOG_TERM`) is
        // widened like the other character strings and reports byte counts.
        buf = [0xABCDu16; 32];
        assert_eq!(
            get_info_w(
                dbc,
                42,
                buf.as_mut_ptr().cast(),
                (buf.len() * 2) as i16,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(length, 14);
        assert_eq!(&buf[..8], wide("catalog").as_slice());
        assert_eq!(buf[8], 0xABCD);

        // 7. Numeric output ignores a negative, odd, or null destination.
        small_value = 0;
        assert_eq!(get_info_w(dbc, 1, small_ptr, -1, &mut length), SQL_SUCCESS);
        assert_eq!(small_value, 1);
        uint_value = 0;
        assert_eq!(get_info_w(dbc, 81, uint_ptr, 3, &mut length), SQL_SUCCESS);
        assert_eq!(uint_value, 23);
        assert_eq!(
            get_info_w(dbc, 81, std::ptr::null_mut(), 0, &mut length),
            SQL_SUCCESS
        );
        assert_eq!(length, 4);
        assert_eq!(diag_return(dbc), SQL_NO_DATA);

        // 8. A 4-byte buffer keeps one unit plus the NUL and posts 01004.
        let mut small = [0xABCDu16; 4];
        assert_eq!(
            get_info_w(dbc, 6, small.as_mut_ptr().cast(), 4, &mut length),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(length, 26);
        assert_eq!(&small[..2], &[b'f' as u16, 0]);
        assert_eq!(small[2], 0xABCD);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"01004"
        );

        // 9. 26 bytes truncates to 12 units + NUL; 28 bytes fits and clears
        // the prior record.
        let mut boundary = [0xABCDu16; 14];
        assert_eq!(
            get_info_w(dbc, 6, boundary.as_mut_ptr().cast(), 26, &mut length),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(length, 26);
        assert_eq!(&boundary[..13], wide("flex_odbc.dl").as_slice());
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"01004"
        );
        boundary = [0xABCDu16; 14];
        assert_eq!(
            get_info_w(dbc, 6, boundary.as_mut_ptr().cast(), 28, &mut length),
            SQL_SUCCESS
        );
        assert_eq!(length, 26);
        assert_eq!(&boundary[..14], wide("flex_odbc.dll").as_slice());
        assert_eq!(diag_return(dbc), SQL_NO_DATA);

        // 10. A 2-byte buffer writes only the NUL unit and warns.
        let mut narrow = [0xABCDu16; 4];
        assert_eq!(
            get_info_w(dbc, 6, narrow.as_mut_ptr().cast(), 2, &mut length),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(narrow[0], 0);
        assert_eq!(narrow[1], 0xABCD);
        assert_eq!(length, 26);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"01004"
        );

        // 11. A zero buffer length leaves the buffer untouched and succeeds
        // with no record.
        buf = [0xABCDu16; 32];
        assert_eq!(
            get_info_w(dbc, 6, buf.as_mut_ptr().cast(), 0, &mut length),
            SQL_SUCCESS
        );
        assert_eq!(length, 26);
        assert!(buf.iter().all(|&unit| unit == 0xABCD));
        assert_eq!(diag_return(dbc), SQL_NO_DATA);

        // 12. A negative BufferLength on character output is HY090.
        buf = [0xABCDu16; 32];
        length = -7;
        assert_eq!(
            get_info_w(dbc, 6, buf.as_mut_ptr().cast(), -2, &mut length),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"HY090"
        );
        assert!(buf.iter().all(|&unit| unit == 0xABCD));
        assert_eq!(length, -7);

        // 13. The wide-only even rule: an odd byte length is HY090.
        buf = [0xABCDu16; 32];
        length = -7;
        assert_eq!(
            get_info_w(dbc, 6, buf.as_mut_ptr().cast(), 7, &mut length),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"HY090"
        );
        assert!(buf.iter().all(|&unit| unit == 0xABCD));
        assert_eq!(length, -7);

        // 14. A null InfoValuePtr ignores BufferLength and reports the bytes.
        for buffer_length in [26i16, -1, 7] {
            length = -7;
            assert_eq!(
                get_info_w(dbc, 6, std::ptr::null_mut(), buffer_length, &mut length),
                SQL_SUCCESS
            );
            assert_eq!(length, 26);
        }

        // 15. A null StringLengthPtr is tolerated; the text is still written.
        buf = [0xABCDu16; 32];
        assert_eq!(
            get_info_w(
                dbc,
                6,
                buf.as_mut_ptr().cast(),
                (buf.len() * 2) as i16,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(&buf[..14], wide("flex_odbc.dll").as_slice());

        // 16. An unsupported InfoType is HYC00, and type resolution precedes
        // the buffer-length check.
        buf = [0xABCDu16; 32];
        length = -7;
        assert_eq!(
            get_info_w(
                dbc,
                9999,
                buf.as_mut_ptr().cast(),
                (buf.len() * 2) as i16,
                &mut length,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"HYC00"
        );
        assert!(buf.iter().all(|&unit| unit == 0xABCD));
        assert_eq!(length, -7);
        assert_eq!(
            get_info_w(dbc, 9999, buf.as_mut_ptr().cast(), -1, &mut length),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"HYC00"
        );
        assert!(buf.iter().all(|&unit| unit == 0xABCD));
        assert_eq!(length, -7);

        // The ANSI form still reports the byte count, 13, for the same value.
        let mut ansi_name = [0u8; 64];
        let mut ansi_length: i16 = -1;
        assert_eq!(
            get_info(
                dbc,
                6,
                ansi_name.as_mut_ptr().cast(),
                ansi_name.len() as i16,
                &mut ansi_length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(ansi_length, 13);
        assert_eq!(&ansi_name[..13], b"flex_odbc.dll");

        // 17. After SQLDisconnect the DBC is still valid; the other host-owned
        // values are 08003, while SQL_ODBC_VER still succeeds with the
        // empty-string default.
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        buf = [0xABCDu16; 32];
        length = -7;
        assert_eq!(
            get_info_w(
                dbc,
                6,
                buf.as_mut_ptr().cast(),
                (buf.len() * 2) as i16,
                &mut length,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"08003"
        );
        assert!(buf.iter().all(|&unit| unit == 0xABCD));
        assert_eq!(length, -7);

        buf = [0xABCDu16; 32];
        length = -7;
        assert_eq!(
            get_info_w(
                dbc,
                77,
                buf.as_mut_ptr().cast(),
                (buf.len() * 2) as i16,
                &mut length,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"08003"
        );

        buf = [0xABCDu16; 32];
        length = -7;
        assert_eq!(
            get_info_w(
                dbc,
                10,
                buf.as_mut_ptr().cast(),
                (buf.len() * 2) as i16,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(length, 0);
        assert_eq!(buf[0], 0);
        assert_eq!(buf[1], 0xABCD);
        assert_eq!(diag_return(dbc), SQL_NO_DATA);

        // 18. Invalid handles: null, the ENV token, and a freed DBC.
        let mut handle_buf = [0xABCDu16; 32];
        let mut handle_length: i16 = -7;
        assert_eq!(
            get_info_w(
                std::ptr::null_mut(),
                6,
                handle_buf.as_mut_ptr().cast(),
                (handle_buf.len() * 2) as i16,
                &mut handle_length,
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            get_info_w(
                env,
                6,
                handle_buf.as_mut_ptr().cast(),
                (handle_buf.len() * 2) as i16,
                &mut handle_length,
            ),
            SQL_INVALID_HANDLE
        );
        let mut freed: SqlHandle = std::ptr::null_mut();
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut freed), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, freed), SQL_SUCCESS);
        assert_eq!(
            get_info_w(
                freed,
                6,
                handle_buf.as_mut_ptr().cast(),
                (handle_buf.len() * 2) as i16,
                &mut handle_length,
            ),
            SQL_INVALID_HANDLE
        );
        assert!(handle_buf.iter().all(|&unit| unit == 0xABCD));
        assert_eq!(handle_length, -7);

        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

#[test]
fn get_info_override_changes_the_reported_value() {
    let mock = mock_path();

    let config = mock_config_at(&mock);
    // Every override is written before SQLAllocHandle(ENV), which reads the
    // driver key once.
    config.set("SqlGetInfo.SQL_GROUP_BY", "1");

    let library = library();
    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let get_info: Symbol<'_, GetInfoFn> =
        unsafe { library.get(b"SQLGetInfo\0") }.expect("SQLGetInfo");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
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

        let mut value: u16 = 0;
        let mut length: i16 = -7;
        assert_eq!(
            get_info(dbc, 88, (&mut value as *mut u16).cast(), 0, &mut length,),
            SQL_SUCCESS
        );
        assert_eq!(value, 1);
        assert_eq!(length, 2);

        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

#[test]
fn get_info_hello_advertisement_and_override_precedence_at_the_abi() {
    let mock = mock_path();

    let env_guard = EnvGuard::new();
    env_guard.set(
        "MOCK_SIDECAR_GET_INFO_VALUES",
        "SQL_GROUP_BY=1,SQL_CATALOG_TERM=db",
    );
    env_guard.remove("MOCK_SIDECAR_WITHHOLD_GET_INFO_VALUES");
    env_guard.remove("MOCK_SIDECAR_GET_INFO_VALUES_MALFORMED");
    let config = mock_config_at(&mock);
    // The ODBCINST override beats the hello advertisement.
    config.set("SqlGetInfo.SQL_GROUP_BY", "2");

    let library = library();
    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let get_info: Symbol<'_, GetInfoFn> =
        unsafe { library.get(b"SQLGetInfo\0") }.expect("SQLGetInfo");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    // SAFETY: the driver owns whatever it allocates and we free it below.
    unsafe {
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);

        // Never connected: the host-owned advertised values answer.
        let mut group_by: u16 = 0;
        let mut length: i16 = -7;
        assert_eq!(
            get_info(dbc, 88, (&mut group_by as *mut u16).cast(), 0, &mut length),
            SQL_SUCCESS
        );
        assert_eq!((group_by, length), (2, 2));

        let mut catalog_term = [0u8; 8];
        let mut length: i16 = -7;
        assert_eq!(
            get_info(dbc, 42, catalog_term.as_mut_ptr().cast(), 8, &mut length),
            SQL_SUCCESS
        );
        assert_eq!(&catalog_term[..3], b"db\0");
        assert_eq!(length, 2);

        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

#[test]
fn get_info_overrides_reach_defaulted_and_yes_no_info_types() {
    let mock = mock_path();

    let config = mock_config_at(&mock);
    // SQL_AGGREGATE_FUNCTIONS is a defaulted SQLUINTEGER (the built-in value is
    // 127); SQL_MULT_RESULT_SETS is a YesNo character value (the built-in value
    // is "Y"). The override is consulted before both.
    config.set("SqlGetInfo.SQL_AGGREGATE_FUNCTIONS", "7");
    config.set("SqlGetInfo.SQL_MULT_RESULT_SETS", "N");

    let library = library();
    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let get_info: Symbol<'_, GetInfoFn> =
        unsafe { library.get(b"SQLGetInfo\0") }.expect("SQLGetInfo");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    // SAFETY: the driver owns whatever it allocates and we free it below.
    unsafe {
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);

        // Never connected: the host-owned defaults and their overrides answer.
        let mut aggregate: u32 = 0;
        let mut length: i16 = -7;
        assert_eq!(
            get_info(
                dbc,
                169,
                (&mut aggregate as *mut u32).cast(),
                0,
                &mut length
            ),
            SQL_SUCCESS
        );
        assert_eq!(aggregate, 7);
        assert_eq!(length, 4);

        let mut mult: [u8; 8] = [0; 8];
        let mut length: i16 = -7;
        assert_eq!(
            get_info(dbc, 36, mult.as_mut_ptr().cast(), 8, &mut length),
            SQL_SUCCESS
        );
        assert_eq!(&mult[..2], b"N\0");
        assert_eq!(length, 1);

        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

#[test]
fn get_info_absent_override_keeps_the_default() {
    let _config = mock_config();
    let library = library();
    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let get_info: Symbol<'_, GetInfoFn> =
        unsafe { library.get(b"SQLGetInfo\0") }.expect("SQLGetInfo");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    // SAFETY: the driver owns whatever it allocates and we free it below.
    unsafe {
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);

        let mut value: u16 = 0;
        let mut length: i16 = -7;
        assert_eq!(
            get_info(dbc, 100, (&mut value as *mut u16).cast(), 0, &mut length,),
            SQL_SUCCESS
        );
        assert_eq!(value, 255);
        assert_eq!(length, 2);

        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

#[test]
fn get_info_malformed_override_reports_the_default() {
    let mock = mock_path();

    for malformed in ["not-a-number", "65536"] {
        let config = mock_config_at(&mock);
        config.set("SqlGetInfo.SQL_MAX_COLUMNS_IN_SELECT", malformed);

        let library = library();
        // SAFETY: symbols resolved with the signatures the driver exports.
        let alloc: Symbol<'_, AllocHandleFn> =
            unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
        let free: Symbol<'_, FreeHandleFn> =
            unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
        let get_info: Symbol<'_, GetInfoFn> =
            unsafe { library.get(b"SQLGetInfo\0") }.expect("SQLGetInfo");

        let mut env: SqlHandle = std::ptr::null_mut();
        let mut dbc: SqlHandle = std::ptr::null_mut();
        // SAFETY: the driver owns whatever it allocates and we free it below.
        unsafe {
            assert_eq!(
                alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
                SQL_SUCCESS
            );
            assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);

            let mut value: u16 = 0;
            let mut length: i16 = -7;
            assert_eq!(
                get_info(dbc, 100, (&mut value as *mut u16).cast(), 0, &mut length,),
                SQL_SUCCESS
            );
            assert_eq!(value, 255, "malformed {malformed:?}");
            assert_eq!(length, 2);

            assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
        }
    }
}

#[test]
fn get_info_override_is_visible_before_connect_and_in_the_wide_form() {
    let mock = mock_path();

    let config = mock_config_at(&mock);
    config.set("SqlGetInfo.SQL_DRIVER_ODBC_VER", "03.60");

    let library = library();
    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let get_info: Symbol<'_, GetInfoFn> =
        unsafe { library.get(b"SQLGetInfo\0") }.expect("SQLGetInfo");
    let get_info_w: Symbol<'_, GetInfoFn> =
        unsafe { library.get(b"SQLGetInfoW\0") }.expect("SQLGetInfoW");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    // SAFETY: the driver owns whatever it allocates and we free it below.
    unsafe {
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);

        let mut ansi = [0u8; 16];
        let mut length: i16 = -7;
        assert_eq!(
            get_info(
                dbc,
                77,
                ansi.as_mut_ptr().cast(),
                ansi.len() as i16,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(length, 5);
        assert_eq!(&ansi[..5], b"03.60");

        let mut wide_buf = [0xABCDu16; 16];
        length = -7;
        assert_eq!(
            get_info_w(
                dbc,
                77,
                wide_buf.as_mut_ptr().cast(),
                (wide_buf.len() * 2) as i16,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(length, 10);
        assert_eq!(&wide_buf[..5], &wide("03.60")[..5]);

        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

#[test]
fn get_info_override_does_not_relax_the_connection_rule() {
    let mock = mock_path();

    let config = mock_config_at(&mock);
    config.set("SqlGetInfo.SQL_GROUP_BY", "1");
    config.set("SqlGetInfo.SQL_ODBC_VER", "override");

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
    let get_info: Symbol<'_, GetInfoFn> =
        unsafe { library.get(b"SQLGetInfo\0") }.expect("SQLGetInfo");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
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

        // Both overrides answer on the allocated-but-unconnected DBC.
        let mut value: u16 = 0;
        let mut length: i16 = -7;
        assert_eq!(
            get_info(dbc, 88, (&mut value as *mut u16).cast(), 0, &mut length,),
            SQL_SUCCESS
        );
        assert_eq!(value, 1);

        let mut text = [0u8; 32];
        assert_eq!(
            get_info(
                dbc,
                10,
                text.as_mut_ptr().cast(),
                text.len() as i16,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(length, 8);
        assert_eq!(&text[..8], b"override");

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
        assert_eq!(disconnect(dbc), SQL_SUCCESS);

        // After the disconnect the connection rule is unchanged: an overridden
        // capability is 08003, while SQL_ODBC_VER still answers.
        value = 0;
        length = -7;
        assert_eq!(
            get_info(dbc, 88, (&mut value as *mut u16).cast(), 0, &mut length,),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"08003"
        );

        text = [0u8; 32];
        assert_eq!(
            get_info(
                dbc,
                10,
                text.as_mut_ptr().cast(),
                text.len() as i16,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(length, 8);
        assert_eq!(&text[..8], b"override");

        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

#[test]
fn get_info_txn_capable_override_precedence_and_availability_at_the_abi() {
    let mock = mock_path();

    let env_guard = EnvGuard::new();
    env_guard.set("MOCK_SIDECAR_TXN_CAPABLE", "2");
    env_guard.remove("MOCK_SIDECAR_WITHHOLD_TXN_CAPABLE");
    env_guard.remove("MOCK_SIDECAR_TXN_CAPABLE_FAIL_SQLSTATE");
    env_guard.remove("MOCK_SIDECAR_TXN_CAPABLE_FAIL_MESSAGE");
    env_guard.remove("MOCK_SIDECAR_TXN_CAPABLE_MALFORMED");
    let config = mock_config_at(&mock);
    // The ODBCINST override beats the sidecar's value.
    config.set("SqlGetInfo.SQL_TXN_CAPABLE", "1");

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
    let get_info: Symbol<'_, GetInfoFn> =
        unsafe { library.get(b"SQLGetInfo\0") }.expect("SQLGetInfo");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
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

        // The override does not relax the connection rule.
        let mut value: u16 = 0;
        let mut length: i16 = -7;
        assert_eq!(
            get_info(dbc, 46, (&mut value as *mut u16).cast(), 0, &mut length),
            SQL_ERROR
        );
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

        value = 0;
        length = -7;
        assert_eq!(
            get_info(dbc, 46, (&mut value as *mut u16).cast(), 0, &mut length),
            SQL_SUCCESS
        );
        assert_eq!((value, length), (1, 2));

        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        value = 0;
        length = -7;
        assert_eq!(
            get_info(dbc, 46, (&mut value as *mut u16).cast(), 0, &mut length),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"08003"
        );

        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

#[test]
fn get_info_user_name_override_precedence_and_availability_at_the_abi() {
    let mock = mock_path();

    let env_guard = EnvGuard::new();
    env_guard.set("MOCK_SIDECAR_USER_NAME", "alice");
    env_guard.remove("MOCK_SIDECAR_WITHHOLD_USER_NAME");
    env_guard.remove("MOCK_SIDECAR_USER_NAME_FAIL_SQLSTATE");
    env_guard.remove("MOCK_SIDECAR_USER_NAME_FAIL_MESSAGE");
    env_guard.remove("MOCK_SIDECAR_USER_NAME_MALFORMED");
    let config = mock_config_at(&mock);
    // The ODBCINST override beats the sidecar's value.
    config.set("SqlGetInfo.SQL_USER_NAME", "bob");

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
    let get_info: Symbol<'_, GetInfoFn> =
        unsafe { library.get(b"SQLGetInfo\0") }.expect("SQLGetInfo");
    let get_info_w: Symbol<'_, GetInfoFn> =
        unsafe { library.get(b"SQLGetInfoW\0") }.expect("SQLGetInfoW");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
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

        // The override does not relax the connection rule.
        let mut text = [0u8; 32];
        let mut length: i16 = -7;
        assert_eq!(
            get_info(dbc, 47, text.as_mut_ptr().cast(), 32, &mut length),
            SQL_ERROR
        );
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

        text = [0u8; 32];
        length = -7;
        assert_eq!(
            get_info(dbc, 47, text.as_mut_ptr().cast(), 32, &mut length),
            SQL_SUCCESS
        );
        assert_eq!((&text[..4], length), (&b"bob\0"[..], 3));

        let mut wide = [0u16; 16];
        let mut wide_length: i16 = -7;
        assert_eq!(
            get_info_w(dbc, 47, wide.as_mut_ptr().cast(), 32, &mut wide_length),
            SQL_SUCCESS
        );
        assert_eq!(
            (&wide[..4], wide_length),
            (&[b'b' as u16, b'o' as u16, b'b' as u16, 0][..], 6)
        );

        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        length = -7;
        assert_eq!(
            get_info(dbc, 47, text.as_mut_ptr().cast(), 32, &mut length),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"08003"
        );

        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

#[test]
fn config_missing_file_surfaces_im002_on_connect() {
    let _config = DriverConfigFixture::empty();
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
    let connect: Symbol<'_, ConnectFn> =
        unsafe { library.get(b"SQLConnect\0") }.expect("SQLConnect");

    // SAFETY: live handles from the driver; buffers are valid.
    unsafe {
        let (env, dbc) = config_failed_handles(*alloc, *set_env_attr);
        let mut driver_input = b"DSN=mock;\0".to_vec();
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                driver_input.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        let mut server = b"mock\0".to_vec();
        assert_eq!(
            connect(
                dbc,
                server.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(
            &diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            b"IM002"
        );
        assert!(!diagnostic_message(*get_diag_rec, SQL_HANDLE_DBC, dbc).is_empty());
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

#[test]
fn config_invalid_property_surfaces_im001_on_connect() {
    let _config = DriverConfigFixture::unusable();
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
    let connect: Symbol<'_, ConnectFn> =
        unsafe { library.get(b"SQLConnect\0") }.expect("SQLConnect");

    // SAFETY: live handles from the driver; buffers are valid.
    unsafe {
        let (env, dbc) = config_failed_handles(*alloc, *set_env_attr);
        let mut driver_input = b"DSN=mock;\0".to_vec();
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                driver_input.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        let mut server = b"mock\0".to_vec();
        assert_eq!(
            connect(
                dbc,
                server.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(
            &diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            b"IM001"
        );
        let message = diagnostic_message(*get_diag_rec, SQL_HANDLE_DBC, dbc);
        assert!(
            String::from_utf8_lossy(&message).contains("transport.endpoint"),
            "{}",
            String::from_utf8_lossy(&message)
        );
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

#[test]
fn config_grammar_failures_surface_im001_on_connect() {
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
    let connect: Symbol<'_, ConnectFn> =
        unsafe { library.get(b"SQLConnect\0") }.expect("SQLConnect");

    // Each key fails a grammar rule; loading it fails before any spawn, so
    // allocation is host-only and both connect entrypoints are IM001.
    for (case, expected) in [
        ("transport.endpoint", "transport.endpoint"),
        ("protocol.type", "protocol.type"),
        ("not-a-url", "transport.endpoint"),
    ] {
        let _config = DriverConfigFixture::new();
        match case {
            "transport.endpoint" => {
                _config.set("ProtocolType", "protobuf");
            }
            "protocol.type" => {
                _config.set("TransportEndpoint", "https://127.0.0.1:443");
                _config.set("TransportTokenFile", "token");
            }
            _ => {
                _config.set("ProtocolType", "protobuf");
                _config.set("TransportEndpoint", "not-a-url");
            }
        }

        // SAFETY: live handles from the driver; buffers are valid.
        unsafe {
            let (env, dbc) = config_failed_handles(*alloc, *set_env_attr);
            let mut driver_input = b"DSN=mock;\0".to_vec();
            assert_eq!(
                driver_connect(
                    dbc,
                    std::ptr::null_mut(),
                    driver_input.as_mut_ptr(),
                    -3,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    0,
                ),
                SQL_ERROR
            );
            let mut server = b"mock\0".to_vec();
            assert_eq!(
                connect(
                    dbc,
                    server.as_mut_ptr(),
                    -3,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    0,
                ),
                SQL_ERROR
            );
            assert_eq!(
                &diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
                b"IM001"
            );
            let message = diagnostic_message(*get_diag_rec, SQL_HANDLE_DBC, dbc);
            assert!(
                String::from_utf8_lossy(&message).contains(expected),
                "{case}: {}",
                String::from_utf8_lossy(&message)
            );
            assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
        }
    }
}

#[test]
fn config_unsupported_protocol_surfaces_im001_on_connect() {
    let _config = DriverConfigFixture::new();
    _config.set("ProtocolType", "carrier-pigeon");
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
    let connect: Symbol<'_, ConnectFn> =
        unsafe { library.get(b"SQLConnect\0") }.expect("SQLConnect");

    // SAFETY: live handles from the driver; buffers are valid.
    unsafe {
        let (env, dbc) = config_failed_handles(*alloc, *set_env_attr);
        let mut driver_input = b"DSN=mock;\0".to_vec();
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                driver_input.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        let mut server = b"mock\0".to_vec();
        assert_eq!(
            connect(
                dbc,
                server.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(
            &diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            b"IM001"
        );
        let message = diagnostic_message(*get_diag_rec, SQL_HANDLE_DBC, dbc);
        assert!(
            String::from_utf8_lossy(&message).contains("protocol.type"),
            "{}",
            String::from_utf8_lossy(&message)
        );
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

#[test]
fn config_stale_keys_are_ignored_on_connect() {
    let mock = mock_path();
    let _config = mock_config_at(&mock);
    _config.set("TransportType", "pipe");
    _config.set("SidecarCommand", r"C:\nope.exe");
    _config.set("IpcTimeoutMs", "1");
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

    // SAFETY: live handles from the driver; buffers are valid.
    unsafe {
        let (env, dbc) = config_failed_handles(*alloc, *set_env_attr);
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
            SQL_SUCCESS,
            "stale keys must not defeat the gRPC configuration: {}",
            diagnostic_message(*get_diag_rec, SQL_HANDLE_DBC, dbc)
                .iter()
                .map(|byte| char::from(*byte))
                .collect::<String>()
        );
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

#[test]
fn config_missing_file_surfaces_im002_through_wide_diag() {
    let _config = DriverConfigFixture::empty();
    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let get_diag_rec_w: Symbol<'_, GetDiagRecWFn> =
        unsafe { library.get(b"SQLGetDiagRecW\0") }.expect("SQLGetDiagRecW");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");

    // SAFETY: live handles from the driver; buffers are valid UTF-16.
    unsafe {
        let (env, dbc) = config_failed_handles(*alloc, *set_env_attr);
        let mut driver_input = b"DSN=mock;\0".to_vec();
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                driver_input.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        let mut state = [0u16; 6];
        let mut native_error: i32 = 0;
        let mut message = [0u16; 256];
        let mut length: i16 = 0;
        assert_eq!(
            get_diag_rec_w(
                SQL_HANDLE_DBC,
                dbc,
                1,
                state.as_mut_ptr(),
                &mut native_error,
                message.as_mut_ptr(),
                message.len() as i16,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(&state[..5], &[73u16, 77, 48, 48, 50][..]);
        assert!(length > 0);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

#[test]
fn config_invalid_property_surfaces_im001_through_wide_diag() {
    let _config = DriverConfigFixture::unusable();
    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let get_diag_rec_w: Symbol<'_, GetDiagRecWFn> =
        unsafe { library.get(b"SQLGetDiagRecW\0") }.expect("SQLGetDiagRecW");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");

    // SAFETY: live handles from the driver; buffers are valid UTF-16.
    unsafe {
        let (env, dbc) = config_failed_handles(*alloc, *set_env_attr);
        let mut driver_input = b"DSN=mock;\0".to_vec();
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                driver_input.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        let mut state = [0u16; 6];
        let mut native_error: i32 = 0;
        let mut message = [0u16; 256];
        let mut length: i16 = 0;
        assert_eq!(
            get_diag_rec_w(
                SQL_HANDLE_DBC,
                dbc,
                1,
                state.as_mut_ptr(),
                &mut native_error,
                message.as_mut_ptr(),
                message.len() as i16,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(&state[..5], &[73u16, 77, 48, 48, 49][..]);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

#[test]
fn config_failure_precedes_empty_connection_string() {
    // Missing configuration: an empty input is IM002, not 08001.
    {
        let _config = DriverConfigFixture::empty();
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

        // SAFETY: live handles from the driver; the input is empty.
        unsafe {
            let (env, dbc) = config_failed_handles(*alloc, *set_env_attr);
            assert_eq!(
                driver_connect(
                    dbc,
                    std::ptr::null_mut(),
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
                &diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
                b"IM002"
            );
            assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
        }
    }

    // Unusable configuration: an empty input is IM001, not 08001.
    let _config = DriverConfigFixture::unusable();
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

    // SAFETY: live handles from the driver; the input is empty.
    unsafe {
        let (env, dbc) = config_failed_handles(*alloc, *set_env_attr);
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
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
            &diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            b"IM001"
        );
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

#[test]
fn config_failed_handles_free_without_a_sidecar() {
    let _config = DriverConfigFixture::empty();
    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");

    // SAFETY: live handles from the driver. No sidecar exists, so the frees
    // complete without any request.
    unsafe {
        let (env, dbc) = config_failed_handles(*alloc, *set_env_attr);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

/// Connection-scope attributes through the DLL: the host keeps the handle and
/// state gates, forwards everything else to the sidecar (ADR 0012 decision 3),
/// and the ANSI and wide forms share the policy.
#[test]
fn connection_attributes_through_the_dll() {
    let mock = mock_path();

    let temp = tempfile::tempdir().expect("tempdir");
    let _config = mock_config_at(&mock);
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
    let exec_direct: Symbol<'_, ExecDirectFn> =
        unsafe { library.get(b"SQLExecDirect\0") }.expect("SQLExecDirect");
    let close_cursor: Symbol<'_, CloseCursorFn> =
        unsafe { library.get(b"SQLCloseCursor\0") }.expect("SQLCloseCursor");
    let set_attr: Symbol<'_, SetAttrFn> =
        unsafe { library.get(b"SQLSetConnectAttr\0") }.expect("SQLSetConnectAttr");
    let get_attr: Symbol<'_, GetAttrFn> =
        unsafe { library.get(b"SQLGetConnectAttr\0") }.expect("SQLGetConnectAttr");
    let set_attr_w: Symbol<'_, SetAttrFn> =
        unsafe { library.get(b"SQLSetConnectAttrW\0") }.expect("SQLSetConnectAttrW");
    let get_attr_w: Symbol<'_, GetAttrFn> =
        unsafe { library.get(b"SQLGetConnectAttrW\0") }.expect("SQLGetConnectAttrW");

    let frames = |line: &'static str| -> usize {
        std::fs::read_to_string(&report)
            .unwrap_or_default()
            .lines()
            .filter(|candidate| *candidate == line)
            .count()
    };

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut length: i32 = 0;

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

        // --- Forwarded attributes work before the connection is opened ---
        let mut value: u32 = u32::MAX;
        let get_default = get_attr(
            dbc,
            SQL_ATTR_ACCESS_MODE,
            std::ptr::addr_of_mut!(value).cast(),
            4,
            &mut length,
        );
        assert_eq!(
            get_default,
            SQL_SUCCESS,
            "diagnostics: {:?}",
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc)
        );
        assert_eq!(value, 0, "the ACCESS_MODE default is READ_WRITE");
        let set_before = frames("request set_attribute");
        let get_before = frames("request get_attribute");
        assert_eq!(
            set_attr(
                dbc,
                SQL_ATTR_ACCESS_MODE,
                SQL_MODE_READ_ONLY as *mut c_void,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(frames("request set_attribute"), set_before + 1);
        value = u32::MAX;
        assert_eq!(
            get_attr(
                dbc,
                SQL_ATTR_ACCESS_MODE,
                std::ptr::addr_of_mut!(value).cast(),
                4,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(value, SQL_MODE_READ_ONLY as u32);
        assert_eq!(frames("request get_attribute"), get_before + 1);

        // METADATA_ID is stored per connection: default 0, 0/1 round-trip,
        // HY024 on invalid values, and a 4-byte output width.
        let mut metadata: u32 = u32::MAX;
        assert_eq!(
            get_attr(
                dbc,
                SQL_ATTR_METADATA_ID,
                std::ptr::addr_of_mut!(metadata).cast(),
                4,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(metadata, 0);
        let set_before = frames("request set_attribute");
        let get_before = frames("request get_attribute");
        assert_eq!(
            set_attr(
                dbc,
                SQL_ATTR_METADATA_ID,
                SQL_METADATA_ID_ON as *mut c_void,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(frames("request set_attribute"), set_before + 1);
        let mut metadata_width = [0xAAu8; 8];
        assert_eq!(
            get_attr(
                dbc,
                SQL_ATTR_METADATA_ID,
                metadata_width.as_mut_ptr().cast(),
                8,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(frames("request get_attribute"), get_before + 1);
        assert_eq!(&metadata_width[..4], &1u32.to_le_bytes());
        assert!(metadata_width[4..].iter().all(|byte| *byte == 0xAA));
        for invalid in [2usize, usize::MAX] {
            assert_eq!(
                set_attr(dbc, SQL_ATTR_METADATA_ID, invalid as *mut c_void, 0,),
                SQL_ERROR
            );
            assert_eq!(
                diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
                *b"HY024"
            );
            metadata = 0;
            assert_eq!(
                get_attr(
                    dbc,
                    SQL_ATTR_METADATA_ID,
                    std::ptr::addr_of_mut!(metadata).cast(),
                    4,
                    &mut length,
                ),
                SQL_SUCCESS
            );
            assert_eq!(metadata, 1, "a rejected value leaves the stored one");
        }

        // Connection-scope ASYNC_ENABLE works before connect and sends no
        // attribute frame.
        let set_before = frames("request set_attribute");
        let get_before = frames("request get_attribute");
        let mut pre_connect_async: u32 = u32::MAX;
        assert_eq!(
            get_attr(
                dbc,
                SQL_ATTR_ASYNC_ENABLE,
                std::ptr::addr_of_mut!(pre_connect_async).cast(),
                4,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(pre_connect_async, SQL_ASYNC_ENABLE_OFF as u32);
        assert_eq!(
            set_attr(
                dbc,
                SQL_ATTR_ASYNC_ENABLE,
                SQL_ASYNC_ENABLE_ON as *mut c_void,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            get_attr(
                dbc,
                SQL_ATTR_ASYNC_ENABLE,
                std::ptr::addr_of_mut!(pre_connect_async).cast(),
                4,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(pre_connect_async, SQL_ASYNC_ENABLE_ON as u32);
        assert_eq!(
            set_attr(
                dbc,
                SQL_ATTR_ASYNC_ENABLE,
                SQL_ASYNC_ENABLE_OFF as *mut c_void,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(frames("request set_attribute"), set_before);
        assert_eq!(frames("request get_attribute"), get_before);

        assert_eq!(
            set_attr(dbc, SQL_ATTR_LOGIN_TIMEOUT, 30usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(
            set_attr(dbc, SQL_ATTR_CONNECTION_TIMEOUT, 15usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(
            set_attr(dbc, SQL_ATTR_PACKET_SIZE, 4096usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        // The integer path ignores StringLength; a negative timeout is HY024.
        assert_eq!(
            set_attr(
                dbc,
                SQL_ATTR_CONNECTION_TIMEOUT,
                (-1isize) as *mut c_void,
                7
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"HY024"
        );
        value = 0;
        assert_eq!(
            get_attr(
                dbc,
                SQL_ATTR_CONNECTION_TIMEOUT,
                std::ptr::addr_of_mut!(value).cast(),
                4,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(value, 15, "a rejected value leaves the stored one");
        // Quiet mode round-trips a pointer-width value.
        assert_eq!(
            set_attr(dbc, SQL_ATTR_QUIET_MODE, 0x1234usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        let mut quiet: usize = 0;
        assert_eq!(
            get_attr(
                dbc,
                SQL_ATTR_QUIET_MODE,
                std::ptr::addr_of_mut!(quiet).cast(),
                std::mem::size_of::<usize>() as i32,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(quiet, 0x1234);

        // --- Host-owned gates send no frame ---
        let set_before = frames("request set_attribute");
        let get_before = frames("request get_attribute");
        let mut dead: u32 = 0;
        assert_eq!(
            get_attr(
                dbc,
                SQL_ATTR_CONNECTION_DEAD,
                std::ptr::addr_of_mut!(dead).cast(),
                4,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(dead, 1, "SQL_CD_TRUE");
        assert_eq!(
            set_attr(dbc, SQL_ATTR_CONNECTION_DEAD, std::ptr::null_mut(), 0),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"HY092"
        );
        assert_eq!(
            frames("request set_attribute"),
            set_before,
            "the read-only CONNECTION_DEAD set sends no frame"
        );
        assert_eq!(
            frames("request get_attribute"),
            get_before,
            "the CONNECTION_DEAD get sends no frame"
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
        assert_eq!(
            get_attr(
                dbc,
                SQL_ATTR_CONNECTION_DEAD,
                std::ptr::addr_of_mut!(dead).cast(),
                4,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(dead, 0, "SQL_CD_FALSE");
        // Packet size is a pre-connect attribute.
        let set_before = frames("request set_attribute");
        assert_eq!(
            set_attr(dbc, SQL_ATTR_PACKET_SIZE, 8192usize as *mut c_void, 0),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"HY011"
        );
        assert_eq!(
            frames("request set_attribute"),
            set_before,
            "the post-connect packet-size gate sends no frame"
        );
        value = 0;
        assert_eq!(
            get_attr(
                dbc,
                SQL_ATTR_PACKET_SIZE,
                std::ptr::addr_of_mut!(value).cast(),
                4,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(value, 4096);

        // --- CURRENT_CATALOG is character-valued with byte lengths ---
        let mut unset = [0xFFu8; 8];
        assert_eq!(
            get_attr(
                dbc,
                SQL_ATTR_CURRENT_CATALOG,
                unset.as_mut_ptr().cast(),
                8,
                &mut length,
            ),
            SQL_NO_DATA
        );
        let mut catalog = b"sales\0".to_vec();
        assert_eq!(
            set_attr(
                dbc,
                SQL_ATTR_CURRENT_CATALOG,
                catalog.as_mut_ptr().cast(),
                -3,
            ),
            SQL_SUCCESS
        );
        let mut buffer = [0xFFu8; 8];
        assert_eq!(
            get_attr(
                dbc,
                SQL_ATTR_CURRENT_CATALOG,
                buffer.as_mut_ptr().cast(),
                8,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(length, 5);
        assert_eq!(&buffer[..6], b"sales\0");
        let mut small = [0xFFu8; 4];
        assert_eq!(
            get_attr(
                dbc,
                SQL_ATTR_CURRENT_CATALOG,
                small.as_mut_ptr().cast(),
                4,
                &mut length,
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(
            &diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            b"01004"
        );
        assert_eq!(length, 5);
        assert_eq!(&small[..3], b"sal");
        // A null pointer is HY009 and a negative length is HY090.
        assert_eq!(
            set_attr(dbc, SQL_ATTR_CURRENT_CATALOG, std::ptr::null_mut(), 0,),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"HY009"
        );
        assert_eq!(
            set_attr(
                dbc,
                SQL_ATTR_CURRENT_CATALOG,
                catalog.as_mut_ptr().cast(),
                -5,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"HY090"
        );
        // An empty catalog stores and reads back length 0.
        let mut empty = b"\0".to_vec();
        assert_eq!(
            set_attr(dbc, SQL_ATTR_CURRENT_CATALOG, empty.as_mut_ptr().cast(), 0,),
            SQL_SUCCESS
        );
        assert_eq!(
            get_attr(
                dbc,
                SQL_ATTR_CURRENT_CATALOG,
                buffer.as_mut_ptr().cast(),
                8,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(length, 0);

        // --- Wide forms share the policy ---
        assert_eq!(
            set_attr_w(
                dbc,
                SQL_ATTR_ACCESS_MODE,
                SQL_MODE_READ_ONLY as *mut c_void,
                0,
            ),
            SQL_SUCCESS
        );
        value = 0;
        assert_eq!(
            get_attr_w(
                dbc,
                SQL_ATTR_ACCESS_MODE,
                std::ptr::addr_of_mut!(value).cast(),
                4,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(value, SQL_MODE_READ_ONLY as u32);
        let mut wide_catalog = wide("cat");
        assert_eq!(
            set_attr_w(
                dbc,
                SQL_ATTR_CURRENT_CATALOG,
                wide_catalog.as_mut_ptr().cast(),
                6,
            ),
            SQL_SUCCESS
        );
        let mut wide_output = [0xFFFFu16; 8];
        assert_eq!(
            get_attr_w(
                dbc,
                SQL_ATTR_CURRENT_CATALOG,
                wide_output.as_mut_ptr().cast(),
                16,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(length, 6);
        assert_eq!(&wide_output[..4], wide("cat").as_slice());

        // --- Error mapping ---
        // Autocommit off under SQL_TC_NONE warns 01S02 and keeps ON.
        assert_eq!(
            set_attr(dbc, SQL_ATTR_AUTOCOMMIT, std::ptr::null_mut(), 0),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"01S02"
        );
        // SQL_ATTR_ASYNC_ENABLE is host-owned at connection scope: OFF/ON
        // round-trip at 4 bytes with no attribute frames, and HY024 on any
        // other value.
        let mut async_enable: u32 = u32::MAX;
        let set_before = frames("request set_attribute");
        let get_before = frames("request get_attribute");
        assert_eq!(
            get_attr(
                dbc,
                SQL_ATTR_ASYNC_ENABLE,
                std::ptr::addr_of_mut!(async_enable).cast(),
                4,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(async_enable, SQL_ASYNC_ENABLE_OFF as u32);
        assert_eq!(
            set_attr(
                dbc,
                SQL_ATTR_ASYNC_ENABLE,
                SQL_ASYNC_ENABLE_ON as *mut c_void,
                0,
            ),
            SQL_SUCCESS
        );
        async_enable = 0;
        assert_eq!(
            get_attr(
                dbc,
                SQL_ATTR_ASYNC_ENABLE,
                std::ptr::addr_of_mut!(async_enable).cast(),
                4,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(async_enable, SQL_ASYNC_ENABLE_ON as u32);
        for invalid in [2usize, usize::MAX] {
            assert_eq!(
                set_attr(dbc, SQL_ATTR_ASYNC_ENABLE, invalid as *mut c_void, 0),
                SQL_ERROR
            );
            assert_eq!(
                diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
                *b"HY024"
            );
        }
        assert_eq!(
            set_attr(
                dbc,
                SQL_ATTR_ASYNC_ENABLE,
                SQL_ASYNC_ENABLE_OFF as *mut c_void,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            frames("request set_attribute"),
            set_before,
            "host-owned ASYNC_ENABLE set sends no frame"
        );
        assert_eq!(
            frames("request get_attribute"),
            get_before,
            "host-owned ASYNC_ENABLE get sends no frame"
        );
        // SQL_ATTR_MAX_LENGTH is statement-scoped only (HY092 on connection).
        for value_ptr in [std::ptr::null_mut(), 3usize as *mut c_void] {
            assert_eq!(set_attr(dbc, SQL_ATTR_MAX_LENGTH, value_ptr, 0), SQL_ERROR);
            assert_eq!(
                diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
                *b"HY092"
            );
        }
        assert_eq!(
            get_attr(
                dbc,
                SQL_ATTR_MAX_LENGTH,
                std::ptr::addr_of_mut!(value).cast(),
                4,
                &mut length,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"HY092"
        );
        // An unknown identifier and a statement-only id are HY092.
        for attribute in [9999, SQL_ATTR_QUERY_TIMEOUT] {
            assert_eq!(
                get_attr(
                    dbc,
                    attribute,
                    std::ptr::addr_of_mut!(value).cast(),
                    4,
                    &mut length,
                ),
                SQL_ERROR
            );
            assert_eq!(
                diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
                *b"HY092"
            );
        }

        // --- A pending result set gates CURRENT_CATALOG with 24000 ---
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);
        let mut query = b"select customer_id from customers\0".to_vec();
        assert_eq!(exec_direct(stmt, query.as_mut_ptr(), -3), SQL_SUCCESS);
        let set_before = frames("request set_attribute");
        assert_eq!(
            set_attr(
                dbc,
                SQL_ATTR_CURRENT_CATALOG,
                catalog.as_mut_ptr().cast(),
                -3,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"24000"
        );
        assert_eq!(
            frames("request set_attribute"),
            set_before,
            "the pending-result gate sends no frame"
        );
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);

        // A null connection handle is invalid.
        assert_eq!(
            get_attr(
                std::ptr::null_mut(),
                SQL_ATTR_ACCESS_MODE,
                std::ptr::addr_of_mut!(value).cast(),
                4,
                &mut length,
            ),
            SQL_INVALID_HANDLE
        );

        // --- Forwarded values survive disconnect; dead flips back ---
        assert_eq!(
            set_attr(
                dbc,
                SQL_ATTR_ASYNC_ENABLE,
                SQL_ASYNC_ENABLE_ON as *mut c_void,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        let mut post_disconnect_async: u32 = u32::MAX;
        assert_eq!(
            get_attr(
                dbc,
                SQL_ATTR_ASYNC_ENABLE,
                std::ptr::addr_of_mut!(post_disconnect_async).cast(),
                4,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(post_disconnect_async, SQL_ASYNC_ENABLE_ON as u32);
        assert_eq!(
            set_attr(
                dbc,
                SQL_ATTR_ASYNC_ENABLE,
                SQL_ASYNC_ENABLE_OFF as *mut c_void,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            get_attr(
                dbc,
                SQL_ATTR_CONNECTION_DEAD,
                std::ptr::addr_of_mut!(dead).cast(),
                4,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(dead, 1, "SQL_CD_TRUE");
        value = 0;
        assert_eq!(
            get_attr(
                dbc,
                SQL_ATTR_ACCESS_MODE,
                std::ptr::addr_of_mut!(value).cast(),
                4,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(value, SQL_MODE_READ_ONLY as u32);
        value = 0;
        assert_eq!(
            get_attr(
                dbc,
                SQL_ATTR_METADATA_ID,
                std::ptr::addr_of_mut!(value).cast(),
                4,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            value, 1,
            "the connection METADATA_ID value survives connect and disconnect"
        );

        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }

    env_guard.remove("MOCK_SIDECAR_REPORT");
    env_guard.remove("MOCK_SIDECAR_MODE");
    env_guard.remove("MOCK_SIDECAR_SQLSTATE");
}

// -------------------------------------------------------------------------
// ADR 0039 headless credential-prompt coverage
//
// The ABI DLL is built without `test-seams`, so none of these calls may open
// a dialog. They pin NOPROMPT passthrough, COMPLETE with a complete string,
// the unconditional null-window IM008, and COMPLETE's no-schema 28000 path.
// -------------------------------------------------------------------------

const SQL_DRIVER_COMPLETE: u16 = 1;

fn driver_connect_complete(
    library: &Library,
    dbc: SqlHandle,
    window: SqlHandle,
    text: &str,
) -> (SqlReturn, [u8; 512]) {
    let connect: Symbol<DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let mut input = text.as_bytes().to_vec();
    input.push(0);
    let mut output = [0u8; 512];
    let mut length: i16 = 0;
    let return_code = unsafe {
        connect(
            dbc,
            window,
            input.as_mut_ptr(),
            SQL_NTS_LEN,
            output.as_mut_ptr(),
            output.len() as i16,
            &mut length,
            SQL_DRIVER_COMPLETE,
        )
    };
    (return_code, output)
}

#[test]
fn driver_connect_noprompt_uid_without_pwd_28000_no_prompt() {
    with_mock_env("fail", &[("MOCK_SIDECAR_SQLSTATE", "28000")], |library| {
        let handles = alloc_pair(library);
        let return_code = driver_connect(library, handles.dbc, "Server=db;UID=user;");
        assert_eq!(return_code, SQL_ERROR);
        let get_diag_rec: Symbol<GetDiagRecFn> =
            unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, handles.dbc),
            *b"28000"
        );
        free_pair(library, &handles);
    });
}

#[test]
fn driver_connect_complete_complete_string_connects_no_dialog() {
    with_mock(|library| {
        let handles = alloc_pair(library);
        let (return_code, _) = driver_connect_complete(
            library,
            handles.dbc,
            1234usize as SqlHandle,
            "Server=db;UID=user;PWD=secret;",
        );
        assert_eq!(
            return_code, SQL_SUCCESS,
            "a complete string must connect without a dialog"
        );
        let get_diag_rec: Symbol<GetDiagRecFn> =
            unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
        assert_eq!(
            diagnostic_return(*get_diag_rec, SQL_HANDLE_DBC, handles.dbc),
            SQL_NO_DATA
        );
        free_pair(library, &handles);
    });
}

#[test]
fn driver_connect_complete_null_window_im008() {
    with_mock(|library| {
        let handles = alloc_pair(library);
        let (return_code, output) = driver_connect_complete(
            library,
            handles.dbc,
            std::ptr::null_mut(),
            "Server=db;UID=user;PWD=secret;",
        );
        assert_eq!(return_code, SQL_ERROR);
        assert!(
            output.iter().all(|byte| *byte == 0),
            "the null-window failure wrote an output string"
        );
        let get_diag_rec: Symbol<GetDiagRecFn> =
            unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, handles.dbc),
            *b"IM008"
        );
        free_pair(library, &handles);
    });
}

#[test]
fn driver_connect_complete_28000_no_schema_returns_28000() {
    with_mock_env("fail", &[("MOCK_SIDECAR_SQLSTATE", "28000")], |library| {
        let handles = alloc_pair(library);
        let (return_code, output) = driver_connect_complete(
            library,
            handles.dbc,
            1234usize as SqlHandle,
            "Server=db;UID=user;PWD=wrong;",
        );
        assert_eq!(return_code, SQL_ERROR);
        assert!(
            output.iter().all(|byte| *byte == 0),
            "the 28000 failure wrote an output string"
        );
        let get_diag_rec: Symbol<GetDiagRecFn> =
            unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, handles.dbc),
            *b"28000"
        );
        free_pair(library, &handles);
    });
}

#[test]
fn driver_connect_noprompt_pwd_without_uid_im001() {
    let temp = tempfile::tempdir().expect("tempdir");
    let report = temp.path().join("report.log");
    let report_text = report.display().to_string();
    with_mock_env("ok", &[("MOCK_SIDECAR_REPORT", &report_text)], |library| {
        let handles = alloc_pair(library);
        let return_code = driver_connect(library, handles.dbc, "Server=db;PWD=secret;");
        assert_eq!(return_code, SQL_ERROR);
        let get_diag_rec: Symbol<GetDiagRecFn> =
            unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, handles.dbc),
            *b"IM001"
        );
        let recorded = std::fs::read_to_string(&report).unwrap_or_default();
        assert!(
            !recorded.lines().any(|line| line == "request connect"),
            "a non-prompt IM001 must not send connect: {recorded}"
        );
        free_pair(library, &handles);
    });
}

#[test]
fn driver_connect_complete_pwd_without_uid_no_schema_or_user_property_im001() {
    let temp = tempfile::tempdir().expect("tempdir");
    let report = temp.path().join("report.log");
    let report_text = report.display().to_string();
    with_mock_env("ok", &[("MOCK_SIDECAR_REPORT", &report_text)], |library| {
        let handles = alloc_pair(library);
        let (return_code, _) = driver_connect_complete(
            library,
            handles.dbc,
            1234usize as SqlHandle,
            "Server=db;PWD=secret;",
        );
        assert_eq!(return_code, SQL_ERROR);
        let get_diag_rec: Symbol<GetDiagRecFn> =
            unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, handles.dbc),
            *b"IM001",
            "COMPLETE with no schema must report IM001, never IM008"
        );
        let recorded = std::fs::read_to_string(&report).unwrap_or_default();
        assert!(
            !recorded.lines().any(|line| line == "request connect"),
            "the missing-UID no-schema path must not send connect: {recorded}"
        );
        free_pair(library, &handles);
    });
}

// -------------------------------------------------------------------------
// SQLBrowseConnect/SQLBrowseConnectW ABI coverage
// -------------------------------------------------------------------------

const SQL_API_SQLBROWSECONNECT_ABI: u16 = 55;

type BrowseConnectFn =
    unsafe extern "system" fn(SqlHandle, *mut u8, i16, *mut u8, i16, *mut i16) -> SqlReturn;

fn browse_connect_dll(
    library: &Library,
    dbc: SqlHandle,
    input: &str,
    output: &mut [u8],
) -> (SqlReturn, i16) {
    let browse: Symbol<'_, BrowseConnectFn> =
        unsafe { library.get(b"SQLBrowseConnect\0") }.expect("SQLBrowseConnect");
    let mut text = input.as_bytes().to_vec();
    text.push(0);
    let mut length: i16 = 0;
    let return_code = unsafe {
        browse(
            dbc,
            text.as_mut_ptr(),
            SQL_NTS_LEN,
            output.as_mut_ptr(),
            output.len() as i16,
            &mut length,
        )
    };
    (return_code, length)
}

#[test]
fn browse_connect_unsupported_sidecar_hyc00() {
    let temp = tempfile::tempdir().expect("tempdir");
    let report = temp.path().join("report.log");
    let report_text = report.display().to_string();
    with_mock_env(
        "ok",
        &[
            ("MOCK_SIDECAR_BROWSE_CONNECT", "0"),
            ("MOCK_SIDECAR_REPORT", &report_text),
        ],
        |library| {
            let handles = alloc_pair(library);
            let before = std::fs::read_to_string(&report).unwrap_or_default();
            let alloc_before = before
                .lines()
                .filter(|line| *line == "request alloc_connect")
                .count();
            let mut output = [0u8; 256];
            let (return_code, _) =
                browse_connect_dll(library, handles.dbc, "DSN=mock;", &mut output);
            assert_eq!(return_code, SQL_ERROR);
            let get_diag_rec: Symbol<GetDiagRecFn> =
                unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
            assert_eq!(
                diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, handles.dbc),
                *b"HYC00"
            );
            let recorded = std::fs::read_to_string(&report).unwrap_or_default();
            for frame in ["request browse_connect", "request connect"] {
                assert!(
                    !recorded.lines().any(|line| line == frame),
                    "the capability gate sent {frame}: {recorded}"
                );
            }
            assert_eq!(
                recorded
                    .lines()
                    .filter(|line| *line == "request alloc_connect")
                    .count(),
                alloc_before,
                "the capability gate sent an additional alloc_connect: {recorded}"
            );
            free_pair(library, &handles);
        },
    );
}

#[test]
fn browse_connect_invalid_handle() {
    with_mock(|library| {
        let handles = alloc_pair(library);
        let mut output = [0u8; 256];
        let (null_code, _) =
            browse_connect_dll(library, std::ptr::null_mut(), "DSN=mock;", &mut output);
        assert_eq!(null_code, SQL_INVALID_HANDLE);
        let (wrong_code, _) = browse_connect_dll(library, handles.env, "DSN=mock;", &mut output);
        assert_eq!(wrong_code, SQL_INVALID_HANDLE);
        free_pair(library, &handles);
    });
}

#[test]
fn browse_connect_get_functions_supported() {
    with_mock(|library| {
        let handles = alloc_pair(library);
        assert_eq!(
            driver_connect(library, handles.dbc, "DSN=mock;"),
            SQL_SUCCESS
        );
        let get_functions: Symbol<GetFunctionsFn> =
            unsafe { library.get(b"SQLGetFunctions\0") }.expect("SQLGetFunctions");
        let mut supported: u16 = 0;
        assert_eq!(
            unsafe { get_functions(handles.dbc, SQL_API_SQLBROWSECONNECT_ABI, &mut supported,) },
            SQL_SUCCESS
        );
        assert_eq!(supported, SQL_TRUE);

        let mut bitmap = vec![0u16; SQL_API_ODBC3_ALL_FUNCTIONS_SIZE];
        assert_eq!(
            unsafe {
                get_functions(
                    handles.dbc,
                    SQL_API_ODBC3_ALL_FUNCTIONS,
                    bitmap.as_mut_ptr(),
                )
            },
            SQL_SUCCESS
        );
        assert!(sql_func_exists(&bitmap, SQL_API_SQLBROWSECONNECT_ABI));
        let set_bits: usize = bitmap.iter().map(|word| word.count_ones() as usize).sum();
        assert_eq!(set_bits, 67);

        let mut array = vec![0u16; SQL_API_ALL_FUNCTIONS_SIZE];
        assert_eq!(
            unsafe { get_functions(handles.dbc, SQL_API_ALL_FUNCTIONS, array.as_mut_ptr(),) },
            SQL_SUCCESS
        );
        assert_eq!(array[usize::from(SQL_API_SQLBROWSECONNECT_ABI)], SQL_TRUE);
        let represented = array.iter().filter(|value| **value == SQL_TRUE).count();
        assert_eq!(represented, 47);
        free_pair(library, &handles);
    });
}

#[test]
fn browse_connect_get_functions_false_when_sidecar_withholds_capability() {
    with_mock_env("ok", &[("MOCK_SIDECAR_BROWSE_CONNECT", "0")], |library| {
        let handles = alloc_pair(library);
        assert_eq!(
            driver_connect(library, handles.dbc, "DSN=mock;"),
            SQL_SUCCESS
        );
        let get_functions: Symbol<GetFunctionsFn> =
            unsafe { library.get(b"SQLGetFunctions\0") }.expect("SQLGetFunctions");
        let mut supported: u16 = 0;
        assert_eq!(
            unsafe { get_functions(handles.dbc, SQL_API_SQLBROWSECONNECT_ABI, &mut supported,) },
            SQL_SUCCESS
        );
        assert_eq!(supported, SQL_FALSE);

        let mut bitmap = vec![0u16; SQL_API_ODBC3_ALL_FUNCTIONS_SIZE];
        assert_eq!(
            unsafe {
                get_functions(
                    handles.dbc,
                    SQL_API_ODBC3_ALL_FUNCTIONS,
                    bitmap.as_mut_ptr(),
                )
            },
            SQL_SUCCESS
        );
        assert!(!sql_func_exists(&bitmap, SQL_API_SQLBROWSECONNECT_ABI));
        let set_bits: usize = bitmap.iter().map(|word| word.count_ones() as usize).sum();
        assert_eq!(set_bits, 66);

        let mut array = vec![0u16; SQL_API_ALL_FUNCTIONS_SIZE];
        assert_eq!(
            unsafe { get_functions(handles.dbc, SQL_API_ALL_FUNCTIONS, array.as_mut_ptr(),) },
            SQL_SUCCESS
        );
        assert_eq!(array[usize::from(SQL_API_SQLBROWSECONNECT_ABI)], SQL_FALSE);
        let represented = array.iter().filter(|value| **value == SQL_TRUE).count();
        assert_eq!(represented, 46);
        free_pair(library, &handles);
    });
}

#[test]
fn browse_connect_through_the_dll() {
    with_mock(|library| {
        let handles = alloc_pair(library);
        let disconnect: Symbol<DisconnectFn> =
            unsafe { library.get(b"SQLDisconnect\0") }.expect("SQLDisconnect");
        let mut output = [0u8; 256];

        let (code, length) = browse_connect_dll(library, handles.dbc, "DSN=mock;", &mut output);
        assert_eq!(code, SQL_NEED_DATA);
        let expected_one = b"SERVER:Server={db1,db2};UID:User=?;PWD:Password=?";
        assert_eq!(length as usize, expected_one.len());
        assert_eq!(&output[..expected_one.len()], expected_one, "level one");

        let (code, length) = browse_connect_dll(library, handles.dbc, "SERVER=db1;", &mut output);
        assert_eq!(code, SQL_NEED_DATA);
        let expected_two = b"*DATABASE:Database={app,test}";
        assert_eq!(length as usize, expected_two.len());
        assert_eq!(&output[..expected_two.len()], expected_two, "level two");

        let (code, length) = browse_connect_dll(
            library,
            handles.dbc,
            "SERVER=db1;DATABASE=app;",
            &mut output,
        );
        assert_eq!(code, SQL_SUCCESS);
        let expected_done = b"SERVER=db1;DATABASE=app;";
        assert_eq!(length as usize, expected_done.len());
        assert_eq!(
            &output[..expected_done.len()],
            expected_done,
            "completed string"
        );
        assert_eq!(unsafe { disconnect(handles.dbc) }, SQL_SUCCESS);
        free_pair(library, &handles);
    });
}

#[test]
fn browse_connect_with_uid_and_pwd_completes_through_the_dll() {
    with_mock(|library| {
        let handles = alloc_pair(library);
        let disconnect: Symbol<'_, DisconnectFn> =
            unsafe { library.get(b"SQLDisconnect\0") }.expect("SQLDisconnect");
        let mut output = [0u8; 256];

        let (code, _) = browse_connect_dll(library, handles.dbc, "DSN=mock;", &mut output);
        assert_eq!(code, SQL_NEED_DATA);
        let (code, _) = browse_connect_dll(library, handles.dbc, "SERVER=db1;", &mut output);
        assert_eq!(code, SQL_NEED_DATA);
        let (code, length) = browse_connect_dll(
            library,
            handles.dbc,
            "SERVER=db1;UID=alice;PWD=secret;DATABASE=app;",
            &mut output,
        );
        assert_eq!(
            code,
            SQL_SUCCESS,
            "{}",
            diag_message(library, SQL_HANDLE_DBC, handles.dbc)
        );
        let expected_done = b"SERVER=db1;UID=alice;PWD=secret;DATABASE=app;";
        assert_eq!(length as usize, expected_done.len());
        assert_eq!(
            &output[..expected_done.len()],
            expected_done,
            "completed string restores PWD from Basic material"
        );
        assert_eq!(unsafe { disconnect(handles.dbc) }, SQL_SUCCESS);
        free_pair(library, &handles);
    });
}
