#![allow(non_snake_case)]
// ABI test binaries are test-only; clippy's test allowances do not cover
// helper functions outside `#[test]`, and the DLL calls are raw C ABI.
#![allow(clippy::expect_used, clippy::panic, clippy::undocumented_unsafe_blocks)]
#![allow(clippy::too_many_lines)]

mod common;

use common::*;

/// The composed host diagnostic prefix (`[Flex Connect][flex-odbc]`).
const HOST_PREFIX: &str = "[Flex Connect][flex-odbc]";
/// `SQL_DBMS_NAME` InfoType.
const SQL_DBMS_NAME: u16 = 17;

fn host_message(text: &str) -> String {
    format!("{HOST_PREFIX}{text}")
}

/// `SQLGetDiagRecW` through the real DLL: UTF-16LE state and message, `SQLWCHAR`
/// unit counts, pair-safe truncation, and ANSI parity. No record is posted by
/// the wide read itself.
#[test]
fn get_diag_rec_w_through_the_dll() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let _config = DriverConfigFixture::with_sidecar(mock.as_path());

    let env_guard = EnvGuard::new();
    // The sidecar reads these at spawn, before SQLAllocHandle(ENV).
    env_guard.set("MOCK_SIDECAR_SQLSTATE", "42S02");
    env_guard.set("MOCK_SIDECAR_MESSAGE", "ab😀cd");

    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let set_stmt_attr: Symbol<'_, SetAttrFn> =
        unsafe { library.get(b"SQLSetStmtAttr\0") }.expect("SQLSetStmtAttr");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let get_diag_rec_w: Symbol<'_, GetDiagRecWFn> =
        unsafe { library.get(b"SQLGetDiagRecW\0") }.expect("SQLGetDiagRecW");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let exec_direct: Symbol<'_, ExecDirectFn> =
        unsafe { library.get(b"SQLExecDirect\0") }.expect("SQLExecDirect");
    let exec_direct_w: Symbol<'_, ExecDirectWFn> =
        unsafe { library.get(b"SQLExecDirectW\0") }.expect("SQLExecDirectW");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();

    // SAFETY: the driver owns whatever it allocates and we free it below.
    unsafe {
        // Setup: the ENV becomes usable, then a bad ODBC version records HY024
        // before any DBC exists, so the set-too-late HY010 rule cannot interfere.
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 99usize as *mut c_void, 0),
            SQL_ERROR
        );

        // Step 12a: the ENV HY024 record is readable through the wide form.
        let mut state = [0xFFFFu16; 6];
        let mut native_error: i32 = -1;
        let mut message = [0u16; 128];
        let mut length: i16 = -1;
        assert_eq!(
            get_diag_rec_w(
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
        assert_eq!(
            state,
            [
                b'H' as u16,
                b'Y' as u16,
                b'0' as u16,
                b'2' as u16,
                b'4' as u16,
                0
            ]
        );

        // Setup: failure to allocate a STMT before connect records 08003 on the
        // DBC, read through the wide form (step 12b).
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_ERROR);
        assert!(stmt.is_null());
        let mut dbc_state = [0xFFFFu16; 6];
        assert_eq!(
            get_diag_rec_w(
                SQL_HANDLE_DBC,
                dbc,
                1,
                dbc_state.as_mut_ptr(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            dbc_state,
            [
                b'0' as u16,
                b'8' as u16,
                b'0' as u16,
                b'0' as u16,
                b'3' as u16,
                0
            ]
        );

        // Connect and allocate the statement for the remaining assertions.
        let mut connect_text = b"DSN=mock;\0".to_vec();
        let mut connect_output = [0u8; 128];
        let mut connect_output_length: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                connect_text.as_mut_ptr(),
                -3,
                connect_output.as_mut_ptr(),
                connect_output.len() as i16,
                &mut connect_output_length,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);

        // Step 1: setting a read-only statement attribute records HY092; the
        // wide read returns five units plus NUL, the UTF-16 host message,
        // native 0, and the full unit count.
        assert_eq!(
            set_stmt_attr(stmt, SQL_ATTR_ROW_NUMBER, std::ptr::null_mut(), 0),
            SQL_ERROR
        );
        let hy092 = host_message(
            "Invalid attribute/option identifier: SQL_ATTR_ROW_NUMBER is a read-only attribute",
        );
        let hy092_units: Vec<u16> = hy092.encode_utf16().collect();
        let mut state = [0xFFFFu16; 6];
        let mut native_error: i32 = -1;
        let mut message = [0u16; 128];
        let mut length: i16 = -1;
        assert_eq!(
            get_diag_rec_w(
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
        assert_eq!(
            state,
            [
                b'H' as u16,
                b'Y' as u16,
                b'0' as u16,
                b'9' as u16,
                b'2' as u16,
                0
            ]
        );
        assert_eq!(native_error, 0);
        assert_eq!(&message[..hy092_units.len()], hy092_units.as_slice());
        assert_eq!(message[hy092_units.len()], 0);
        assert_eq!(length, hy092_units.len() as i16);

        // Step 2: BufferLength 8 keeps 7 units plus NUL and warns with the full
        // count. The truncation adds no record: RecNumber 2 is SQL_NO_DATA, and
        // record 1 is still readable.
        let mut truncated = [0xFFFFu16; 8];
        let mut length: i16 = -1;
        assert_eq!(
            get_diag_rec_w(
                SQL_HANDLE_STMT,
                stmt,
                1,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                truncated.as_mut_ptr(),
                truncated.len() as i16,
                &mut length,
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(&truncated[..7], &hy092_units[..7]);
        assert_eq!(truncated[7], 0);
        assert_eq!(length, hy092_units.len() as i16);

        let mut missing_state = [0xFFFFu16; 6];
        let mut missing_native: i32 = -1;
        let mut missing_message = [0xFFFFu16; 8];
        let mut missing_length: i16 = -7;
        assert_eq!(
            get_diag_rec_w(
                SQL_HANDLE_STMT,
                stmt,
                2,
                missing_state.as_mut_ptr(),
                &mut missing_native,
                missing_message.as_mut_ptr(),
                missing_message.len() as i16,
                &mut missing_length,
            ),
            SQL_NO_DATA
        );
        assert_eq!(missing_state, [0xFFFFu16; 6]);
        assert_eq!(missing_native, -1);
        assert_eq!(missing_message, [0xFFFFu16; 8]);
        assert_eq!(missing_length, -7);
        assert_eq!(
            get_diag_rec_w(
                SQL_HANDLE_STMT,
                stmt,
                1,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                message.as_mut_ptr(),
                message.len() as i16,
                &mut length,
            ),
            SQL_SUCCESS
        );

        // Step 6: a negative BufferLength is SQL_ERROR after the state and
        // native error are written; TextLengthPtr keeps its sentinel.
        let mut state = [0xFFFFu16; 6];
        let mut native_error: i32 = -1;
        let mut untouched = [0xFFFFu16; 8];
        let mut sentinel_length: i16 = -7;
        assert_eq!(
            get_diag_rec_w(
                SQL_HANDLE_STMT,
                stmt,
                1,
                state.as_mut_ptr(),
                &mut native_error,
                untouched.as_mut_ptr(),
                -1,
                &mut sentinel_length,
            ),
            SQL_ERROR
        );
        assert_eq!(
            state,
            [
                b'H' as u16,
                b'Y' as u16,
                b'0' as u16,
                b'9' as u16,
                b'2' as u16,
                0
            ]
        );
        assert_eq!(native_error, 0);
        assert_eq!(untouched, [0xFFFFu16; 8]);
        assert_eq!(sentinel_length, -7);

        // Step 13: the HY092 record read through ANSI and wide has the same
        // state and (ASCII) message text.
        let mut ansi_state = [0u8; 6];
        let mut ansi_native: i32 = -1;
        let mut ansi_message = [0u8; 128];
        let mut ansi_length: i16 = -1;
        assert_eq!(
            get_diag_rec(
                SQL_HANDLE_STMT,
                stmt,
                1,
                ansi_state.as_mut_ptr(),
                &mut ansi_native,
                ansi_message.as_mut_ptr(),
                ansi_message.len() as i16,
                &mut ansi_length,
            ),
            SQL_SUCCESS
        );
        let mut wide_state = [0xFFFFu16; 6];
        let mut wide_native: i32 = -1;
        let mut wide_message = [0u16; 128];
        let mut wide_length: i16 = -1;
        assert_eq!(
            get_diag_rec_w(
                SQL_HANDLE_STMT,
                stmt,
                1,
                wide_state.as_mut_ptr(),
                &mut wide_native,
                wide_message.as_mut_ptr(),
                wide_message.len() as i16,
                &mut wide_length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(wide_native, ansi_native);
        assert_eq!(wide_length, ansi_length);
        for index in 0..6 {
            assert_eq!(wide_state[index], u16::from(ansi_state[index]));
        }
        let ansi_units: Vec<u16> = ansi_message[..ansi_length as usize]
            .iter()
            .map(|byte| u16::from(*byte))
            .collect();
        assert_eq!(&wide_message[..wide_length as usize], ansi_units.as_slice());

        // Step 7: a null SQLExecDirect text records HY009.
        assert_eq!(exec_direct(stmt, std::ptr::null_mut(), -5), SQL_ERROR);
        let hy009 = host_message("Invalid use of null pointer");
        let hy009_units: Vec<u16> = hy009.encode_utf16().collect();
        let mut state = [0xFFFFu16; 6];
        let mut native_error: i32 = -1;
        let mut message = [0u16; 64];
        let mut length: i16 = -1;
        assert_eq!(
            get_diag_rec_w(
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
        assert_eq!(
            state,
            [
                b'H' as u16,
                b'Y' as u16,
                b'0' as u16,
                b'0' as u16,
                b'9' as u16,
                0
            ]
        );
        assert_eq!(native_error, 0);
        assert_eq!(&message[..hy009_units.len()], hy009_units.as_slice());
        assert_eq!(message[hy009_units.len()], 0);
        assert_eq!(length, hy009_units.len() as i16);

        // Step 8: a FAIL query records 42S02 with the host-prefixed UTF-16
        // sidecar message (`ab😀cd` is six units; with the 25-unit prefix the
        // composed message is 31 units).
        let mut fail = wide("select 1 FAIL");
        assert_eq!(exec_direct_w(stmt, fail.as_mut_ptr(), -3), SQL_ERROR);
        let emoji = host_message("ab😀cd");
        let emoji_units: Vec<u16> = emoji.encode_utf16().collect();
        assert_eq!(emoji_units.len(), 31);
        let mut state = [0xFFFFu16; 6];
        let mut native_error: i32 = -1;
        let mut message = [0u16; 64];
        let mut length: i16 = -1;
        assert_eq!(
            get_diag_rec_w(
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
        assert_eq!(
            state,
            [
                b'4' as u16,
                b'2' as u16,
                b'S' as u16,
                b'0' as u16,
                b'2' as u16,
                0
            ]
        );
        assert_eq!(native_error, 0);
        assert_eq!(&message[..emoji_units.len()], emoji_units.as_slice());
        assert_eq!(message[emoji_units.len()], 0);
        assert_eq!(length, emoji_units.len() as i16);

        // Step 3: BufferLength 29 would split the surrogate pair after the
        // prefix and `ab`; the helper backs off to whole units plus NUL and
        // reports the full count.
        let mut pair = [0xFFFFu16; 32];
        let mut length: i16 = -1;
        assert_eq!(
            get_diag_rec_w(
                SQL_HANDLE_STMT,
                stmt,
                1,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                pair.as_mut_ptr(),
                29,
                &mut length,
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(&pair[..27], &emoji_units[..27]);
        assert_eq!(pair[27], 0);
        assert_eq!(pair[28], 0xFFFF);
        assert_eq!(length, emoji_units.len() as i16);

        // Step 4: BufferLength 1 writes only the NUL and warns.
        let mut tiny = [0xFFFFu16; 1];
        let mut length: i16 = -1;
        assert_eq!(
            get_diag_rec_w(
                SQL_HANDLE_STMT,
                stmt,
                1,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                tiny.as_mut_ptr(),
                1,
                &mut length,
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(tiny, [0]);
        assert_eq!(length, emoji_units.len() as i16);

        // Step 5: BufferLength 0 leaves the buffer untouched, reports the full
        // count, and succeeds.
        let mut untouched = [0xFFFFu16; 4];
        let mut length: i16 = -1;
        assert_eq!(
            get_diag_rec_w(
                SQL_HANDLE_STMT,
                stmt,
                1,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                untouched.as_mut_ptr(),
                0,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(untouched, [0xFFFFu16; 4]);
        assert_eq!(length, emoji_units.len() as i16);

        // Step 9: each null output is independently tolerated.
        let mut message = [0u16; 64];
        let mut length: i16 = -1;
        assert_eq!(
            get_diag_rec_w(
                SQL_HANDLE_STMT,
                stmt,
                1,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                message.as_mut_ptr(),
                message.len() as i16,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(&message[..emoji_units.len()], emoji_units.as_slice());
        assert_eq!(length, emoji_units.len() as i16);

        let mut length: i16 = -1;
        assert_eq!(
            get_diag_rec_w(
                SQL_HANDLE_STMT,
                stmt,
                1,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                64,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(length, emoji_units.len() as i16);

        let mut message = [0u16; 64];
        assert_eq!(
            get_diag_rec_w(
                SQL_HANDLE_STMT,
                stmt,
                1,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                message.as_mut_ptr(),
                message.len() as i16,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(&message[..emoji_units.len()], emoji_units.as_slice());
        assert_eq!(message[emoji_units.len()], 0);

        let mut state = [0xFFFFu16; 6];
        assert_eq!(
            get_diag_rec_w(
                SQL_HANDLE_STMT,
                stmt,
                1,
                state.as_mut_ptr(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            state,
            [
                b'4' as u16,
                b'2' as u16,
                b'S' as u16,
                b'0' as u16,
                b'2' as u16,
                0
            ]
        );

        // Step 10: RecNumber 0 and -1 are SQL_ERROR with nothing written.
        for rec_number in [0i16, -1i16] {
            let mut state = [0xFFFFu16; 6];
            let mut native_error: i32 = -1;
            let mut message = [0xFFFFu16; 4];
            let mut length: i16 = -7;
            assert_eq!(
                get_diag_rec_w(
                    SQL_HANDLE_STMT,
                    stmt,
                    rec_number,
                    state.as_mut_ptr(),
                    &mut native_error,
                    message.as_mut_ptr(),
                    message.len() as i16,
                    &mut length,
                ),
                SQL_ERROR
            );
            assert_eq!(state, [0xFFFFu16; 6]);
            assert_eq!(native_error, -1);
            assert_eq!(message, [0xFFFFu16; 4]);
            assert_eq!(length, -7);
        }

        // Step 11: RecNumber 2 is SQL_NO_DATA with nothing written; record 1 is
        // still readable.
        let mut state = [0xFFFFu16; 6];
        let mut native_error: i32 = -1;
        let mut message = [0xFFFFu16; 4];
        let mut length: i16 = -7;
        assert_eq!(
            get_diag_rec_w(
                SQL_HANDLE_STMT,
                stmt,
                2,
                state.as_mut_ptr(),
                &mut native_error,
                message.as_mut_ptr(),
                message.len() as i16,
                &mut length,
            ),
            SQL_NO_DATA
        );
        assert_eq!(state, [0xFFFFu16; 6]);
        assert_eq!(native_error, -1);
        assert_eq!(message, [0xFFFFu16; 4]);
        assert_eq!(length, -7);
        let mut readable = [0xFFFFu16; 64];
        assert_eq!(
            get_diag_rec_w(
                SQL_HANDLE_STMT,
                stmt,
                1,
                state.as_mut_ptr(),
                &mut native_error,
                readable.as_mut_ptr(),
                readable.len() as i16,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            state,
            [
                b'4' as u16,
                b'2' as u16,
                b'S' as u16,
                b'0' as u16,
                b'2' as u16,
                0
            ]
        );
        assert_eq!(length, emoji_units.len() as i16);

        // Step 14: the handle check precedes RecNumber; freed and mismatched
        // handles are SQL_INVALID_HANDLE with nothing written.
        let mut state = [0xFFFFu16; 6];
        assert_eq!(
            get_diag_rec_w(
                SQL_HANDLE_STMT,
                std::ptr::null_mut(),
                0,
                state.as_mut_ptr(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(state, [0xFFFFu16; 6]);

        let mut freed_stmt: SqlHandle = std::ptr::null_mut();
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut freed_stmt), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_STMT, freed_stmt), SQL_SUCCESS);
        let mut state = [0xFFFFu16; 6];
        assert_eq!(
            get_diag_rec_w(
                SQL_HANDLE_STMT,
                freed_stmt,
                1,
                state.as_mut_ptr(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(state, [0xFFFFu16; 6]);

        // An ENV token with the DBC handle type is a type mismatch.
        let mut state = [0xFFFFu16; 6];
        assert_eq!(
            get_diag_rec_w(
                SQL_HANDLE_DBC,
                env,
                1,
                state.as_mut_ptr(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(state, [0xFFFFu16; 6]);

        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }

    env_guard.remove("MOCK_SIDECAR_SQLSTATE");
    env_guard.remove("MOCK_SIDECAR_MESSAGE");
}

/// `SQLGetDiagFieldW` through the real DLL: UTF-16LE character fields whose
/// `BufferLength` and `StringLengthPtr` count **bytes**, header fields that
/// ignore `RecNumber`, pair-safe truncation, and no self-posted record.
#[test]
fn get_diag_field_w_through_the_dll() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let _config = DriverConfigFixture::with_sidecar(mock.as_path());

    let env_guard = EnvGuard::new();
    // The sidecar reads these at spawn, before SQLAllocHandle(ENV).
    env_guard.set("MOCK_SIDECAR_SQLSTATE", "42S02");
    env_guard.set("MOCK_SIDECAR_MESSAGE", "ab😀cd");

    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let set_stmt_attr: Symbol<'_, SetAttrFn> =
        unsafe { library.get(b"SQLSetStmtAttr\0") }.expect("SQLSetStmtAttr");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let get_diag_field: Symbol<'_, GetDiagFieldFn> =
        unsafe { library.get(b"SQLGetDiagField\0") }.expect("SQLGetDiagField");
    let get_diag_field_w: Symbol<'_, GetDiagFieldFn> =
        unsafe { library.get(b"SQLGetDiagFieldW\0") }.expect("SQLGetDiagFieldW");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let exec_direct_w: Symbol<'_, ExecDirectWFn> =
        unsafe { library.get(b"SQLExecDirectW\0") }.expect("SQLExecDirectW");
    let disconnect: Symbol<'_, DisconnectFn> =
        unsafe { library.get(b"SQLDisconnect\0") }.expect("SQLDisconnect");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut desc: SqlHandle = std::ptr::null_mut();

    // SAFETY: the driver owns whatever it allocates and we free it below.
    unsafe {
        // Setup: the ENV becomes usable, then a bad ODBC version records HY024
        // before any DBC exists, so the set-too-late HY010 rule cannot interfere.
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 99usize as *mut c_void, 0),
            SQL_ERROR
        );

        // Step 1: the ENV HY024 record through every implemented field.
        let mut number: i32 = -1;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_ENV,
                env,
                0,
                SQL_DIAG_NUMBER,
                (&mut number as *mut i32).cast(),
                -1,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(number, 1);

        let mut return_code: i16 = -1;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_ENV,
                env,
                0,
                SQL_DIAG_RETURNCODE,
                (&mut return_code as *mut i16).cast(),
                7,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(return_code, SQL_ERROR);

        let mut state = [0xFFFFu16; 6];
        let mut length: i16 = -7;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_ENV,
                env,
                1,
                SQL_DIAG_SQLSTATE,
                state.as_mut_ptr().cast(),
                12,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            state,
            [
                b'H' as u16,
                b'Y' as u16,
                b'0' as u16,
                b'2' as u16,
                b'4' as u16,
                0
            ]
        );
        assert_eq!(length, 10);

        let env_message = wide(&host_message("Invalid value 99 for SQL_ATTR_ODBC_VERSION"));
        assert_eq!(env_message.len(), 68);
        let mut message = [0xFFFFu16; 128];
        let mut length: i16 = -7;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_ENV,
                env,
                1,
                SQL_DIAG_MESSAGE_TEXT,
                message.as_mut_ptr().cast(),
                256,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(&message[..env_message.len()], env_message.as_slice());
        assert_eq!(length, 134);

        let mut native_error: i32 = -1;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_ENV,
                env,
                1,
                SQL_DIAG_NATIVE,
                (&mut native_error as *mut i32).cast(),
                -1,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(native_error, 0);

        // Allocating the DBC clears the ENV records.
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);
        let mut number: i32 = -1;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_ENV,
                env,
                0,
                SQL_DIAG_NUMBER,
                (&mut number as *mut i32).cast(),
                -1,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(number, 0);
        let mut return_code: i16 = -1;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_ENV,
                env,
                0,
                SQL_DIAG_RETURNCODE,
                (&mut return_code as *mut i16).cast(),
                -1,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(return_code, SQL_SUCCESS);

        // Step 2: failure to allocate a STMT before connect records 08003 on
        // the DBC.
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_ERROR);
        assert!(stmt.is_null());

        let mut number: i32 = -1;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_DBC,
                dbc,
                0,
                SQL_DIAG_NUMBER,
                (&mut number as *mut i32).cast(),
                -1,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(number, 1);
        let mut return_code: i16 = -1;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_DBC,
                dbc,
                0,
                SQL_DIAG_RETURNCODE,
                (&mut return_code as *mut i16).cast(),
                -1,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(return_code, SQL_ERROR);

        let mut state = [0xFFFFu16; 6];
        let mut length: i16 = -7;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_DBC,
                dbc,
                1,
                SQL_DIAG_SQLSTATE,
                state.as_mut_ptr().cast(),
                12,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            state,
            [
                b'0' as u16,
                b'8' as u16,
                b'0' as u16,
                b'0' as u16,
                b'3' as u16,
                0
            ]
        );
        assert_eq!(length, 10);

        let dbc_message = wide(&host_message("Connection not open"));
        let mut message = [0xFFFFu16; 64];
        let mut length: i16 = -7;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_DBC,
                dbc,
                1,
                SQL_DIAG_MESSAGE_TEXT,
                message.as_mut_ptr().cast(),
                128,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(&message[..dbc_message.len()], dbc_message.as_slice());
        assert_eq!(length, 88);

        let mut native_error: i32 = -1;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_DBC,
                dbc,
                1,
                SQL_DIAG_NATIVE,
                (&mut native_error as *mut i32).cast(),
                -1,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(native_error, 0);

        // Connect and allocate the live statement and descriptor.
        let mut connect_text = b"DSN=mock;\0".to_vec();
        let mut connect_output = [0u8; 128];
        let mut connect_output_length: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                connect_text.as_mut_ptr(),
                -3,
                connect_output.as_mut_ptr(),
                connect_output.len() as i16,
                &mut connect_output_length,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);
        assert_eq!(alloc(SQL_HANDLE_DESC, dbc, &mut desc), SQL_SUCCESS);

        // Step 3: the fresh STMT and DESC report no records.
        for handle_type in [SQL_HANDLE_STMT, SQL_HANDLE_DESC] {
            let handle = if handle_type == SQL_HANDLE_STMT {
                stmt
            } else {
                desc
            };
            let mut number: i32 = -1;
            assert_eq!(
                get_diag_field_w(
                    handle_type,
                    handle,
                    0,
                    SQL_DIAG_NUMBER,
                    (&mut number as *mut i32).cast(),
                    -1,
                    std::ptr::null_mut(),
                ),
                SQL_SUCCESS
            );
            assert_eq!(number, 0);
            let mut return_code: i16 = -1;
            assert_eq!(
                get_diag_field_w(
                    handle_type,
                    handle,
                    0,
                    SQL_DIAG_RETURNCODE,
                    (&mut return_code as *mut i16).cast(),
                    -1,
                    std::ptr::null_mut(),
                ),
                SQL_SUCCESS
            );
            assert_eq!(return_code, SQL_SUCCESS);
        }

        // A record field on a handle with no records is SQL_NO_DATA.
        let mut state = [0xFFFFu16; 6];
        let mut length: i16 = -7;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_STMT,
                stmt,
                1,
                SQL_DIAG_SQLSTATE,
                state.as_mut_ptr().cast(),
                12,
                &mut length,
            ),
            SQL_NO_DATA
        );
        assert_eq!(state, [0xFFFFu16; 6]);
        assert_eq!(length, -7);

        // Step 3b: a warning-only success records SQL_SUCCESS_WITH_INFO, not
        // SQL_ERROR. A substituted cursor type (keyset-driven) warns 01S02.
        assert_eq!(
            set_stmt_attr(
                stmt,
                SQL_ATTR_CURSOR_TYPE,
                std::ptr::dangling_mut::<c_void>(),
                0
            ),
            SQL_SUCCESS_WITH_INFO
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
        let mut return_code: i16 = -1;
        assert_eq!(
            get_diag_field_w(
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
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"01S02"
        );

        // Step 4: setting a read-only statement attribute records HY092.
        assert_eq!(
            set_stmt_attr(stmt, SQL_ATTR_ROW_NUMBER, std::ptr::null_mut(), 0),
            SQL_ERROR
        );

        // Step 4: the state is five units plus NUL and reports ten bytes, not
        // five units.
        for buffer_length in [12i16, 20] {
            let mut state = [0xFFFFu16; 6];
            let mut length: i16 = -7;
            assert_eq!(
                get_diag_field_w(
                    SQL_HANDLE_STMT,
                    stmt,
                    1,
                    SQL_DIAG_SQLSTATE,
                    state.as_mut_ptr().cast(),
                    buffer_length,
                    &mut length,
                ),
                SQL_SUCCESS
            );
            assert_eq!(
                state,
                [
                    b'H' as u16,
                    b'Y' as u16,
                    b'0' as u16,
                    b'9' as u16,
                    b'2' as u16,
                    0
                ]
            );
            assert_eq!(length, 10);
        }

        // Step 3: header fields ignore RecNumber and BufferLength.
        for rec_number in [0i16, 99, -5] {
            let mut number: i32 = -1;
            let mut length: i16 = -7;
            assert_eq!(
                get_diag_field_w(
                    SQL_HANDLE_STMT,
                    stmt,
                    rec_number,
                    SQL_DIAG_NUMBER,
                    (&mut number as *mut i32).cast(),
                    -1,
                    &mut length,
                ),
                SQL_SUCCESS
            );
            assert_eq!(number, 1);
            assert_eq!(length, -7);
        }
        let mut return_code: i16 = -1;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_STMT,
                stmt,
                0,
                SQL_DIAG_RETURNCODE,
                (&mut return_code as *mut i16).cast(),
                7,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(return_code, SQL_ERROR);

        // Step 5: the message reports two bytes per UTF-16 unit.
        let hy092 = wide(&host_message(
            "Invalid attribute/option identifier: SQL_ATTR_ROW_NUMBER is a read-only attribute",
        ));
        let message_units = hy092.len() - 1;
        let mut message = [0xFFFFu16; 128];
        let mut length: i16 = -7;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_STMT,
                stmt,
                1,
                SQL_DIAG_MESSAGE_TEXT,
                message.as_mut_ptr().cast(),
                256,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(&message[..hy092.len()], hy092.as_slice());
        assert_eq!(length, message_units as i16 * 2);

        // Step 6: NATIVE writes the stored integer and ignores BufferLength.
        let mut native_error: i32 = -1;
        let mut length: i16 = -7;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_STMT,
                stmt,
                1,
                SQL_DIAG_NATIVE,
                (&mut native_error as *mut i32).cast(),
                -1,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(native_error, 0);
        assert_eq!(length, -7);

        // Step 7: state truncation warns, keeps the full byte count, and posts
        // no record.
        let mut state = [0xFFFFu16; 6];
        let mut length: i16 = -7;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_STMT,
                stmt,
                1,
                SQL_DIAG_SQLSTATE,
                state.as_mut_ptr().cast(),
                10,
                &mut length,
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(
            &state[..5],
            &[b'H' as u16, b'Y' as u16, b'0' as u16, b'9' as u16, 0]
        );
        assert_eq!(state[5], 0xFFFF);
        assert_eq!(length, 10);
        let mut state = [0xFFFFu16; 6];
        let mut length: i16 = -7;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_STMT,
                stmt,
                1,
                SQL_DIAG_SQLSTATE,
                state.as_mut_ptr().cast(),
                6,
                &mut length,
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(&state[..3], &[b'H' as u16, b'Y' as u16, 0]);
        assert_eq!(state[3], 0xFFFF);
        assert_eq!(length, 10);
        let mut state = [0xFFFFu16; 6];
        let mut length: i16 = -7;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_STMT,
                stmt,
                1,
                SQL_DIAG_SQLSTATE,
                state.as_mut_ptr().cast(),
                12,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            state,
            [
                b'H' as u16,
                b'Y' as u16,
                b'0' as u16,
                b'9' as u16,
                b'2' as u16,
                0
            ]
        );
        assert_eq!(length, 10);
        let mut number: i32 = -1;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_STMT,
                stmt,
                0,
                SQL_DIAG_NUMBER,
                (&mut number as *mut i32).cast(),
                -1,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(number, 1);
        assert_eq!(
            get_diag_rec(
                SQL_HANDLE_STMT,
                stmt,
                2,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_NO_DATA
        );

        // Step 8: the failing query records 42S02 with the host-prefixed UTF-16
        // sidecar message; a 58-byte buffer backs off the split surrogate pair.
        let mut fail = wide("select 1 FAIL");
        assert_eq!(exec_direct_w(stmt, fail.as_mut_ptr(), -3), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"42S02"
        );

        let emoji = wide(&host_message("ab😀cd"));
        assert_eq!(emoji.len(), 32);
        let mut message = [0xFFFFu16; 32];
        let mut length: i16 = -7;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_STMT,
                stmt,
                1,
                SQL_DIAG_MESSAGE_TEXT,
                message.as_mut_ptr().cast(),
                58,
                &mut length,
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(&message[..27], &emoji[..27]);
        assert_eq!(message[27], 0);
        assert_eq!(message[28], 0xFFFF);
        assert_eq!(length, 62);
        let mut number: i32 = -1;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_STMT,
                stmt,
                0,
                SQL_DIAG_NUMBER,
                (&mut number as *mut i32).cast(),
                -1,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(number, 1);
        assert_eq!(
            get_diag_rec(
                SQL_HANDLE_STMT,
                stmt,
                2,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_NO_DATA
        );
        let mut message = [0xFFFFu16; 64];
        let mut length: i16 = -7;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_STMT,
                stmt,
                1,
                SQL_DIAG_MESSAGE_TEXT,
                message.as_mut_ptr().cast(),
                128,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(&message[..emoji.len()], emoji.as_slice());
        assert_eq!(message[emoji.len()], 0xFFFF);
        assert_eq!(length, 62);

        // Step 9: a zero BufferLength leaves the buffer untouched and reports
        // the full byte count.
        let mut untouched = [0xABCDu16; 8];
        let mut length: i16 = -7;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_STMT,
                stmt,
                1,
                SQL_DIAG_SQLSTATE,
                untouched.as_mut_ptr().cast(),
                0,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(untouched, [0xABCDu16; 8]);
        assert_eq!(length, 10);
        let mut untouched = [0xABCDu16; 8];
        let mut length: i16 = -7;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_STMT,
                stmt,
                1,
                SQL_DIAG_MESSAGE_TEXT,
                untouched.as_mut_ptr().cast(),
                0,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(untouched, [0xABCDu16; 8]);
        assert_eq!(length, 62);

        // Step 10: negative and odd character buffer lengths are SQL_ERROR
        // with nothing written and no record posted.
        let mut untouched = [0xFFFFu16; 8];
        let mut length: i16 = -7;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_STMT,
                stmt,
                1,
                SQL_DIAG_SQLSTATE,
                untouched.as_mut_ptr().cast(),
                -1,
                &mut length,
            ),
            SQL_ERROR
        );
        assert_eq!(untouched, [0xFFFFu16; 8]);
        assert_eq!(length, -7);
        let mut length: i16 = -7;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_STMT,
                stmt,
                1,
                SQL_DIAG_MESSAGE_TEXT,
                untouched.as_mut_ptr().cast(),
                7,
                &mut length,
            ),
            SQL_ERROR
        );
        assert_eq!(untouched, [0xFFFFu16; 8]);
        assert_eq!(length, -7);
        let mut number: i32 = -1;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_STMT,
                stmt,
                0,
                SQL_DIAG_NUMBER,
                (&mut number as *mut i32).cast(),
                -1,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(number, 1);

        // Step 11: a null character pointer is tolerated and still reports the
        // byte count.
        let mut length: i16 = -7;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_STMT,
                stmt,
                1,
                SQL_DIAG_SQLSTATE,
                std::ptr::null_mut(),
                12,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(length, 10);
        let mut length: i16 = -7;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_STMT,
                stmt,
                1,
                SQL_DIAG_MESSAGE_TEXT,
                std::ptr::null_mut(),
                128,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(length, 62);

        // Step 12: a null integer pointer is SQL_ERROR with nothing written.
        for identifier in [SQL_DIAG_NUMBER, SQL_DIAG_RETURNCODE, SQL_DIAG_NATIVE] {
            let mut length: i16 = -7;
            assert_eq!(
                get_diag_field_w(
                    SQL_HANDLE_STMT,
                    stmt,
                    1,
                    identifier,
                    std::ptr::null_mut(),
                    -1,
                    &mut length,
                ),
                SQL_ERROR
            );
            assert_eq!(length, -7);
        }
        let mut number: i32 = -1;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_STMT,
                stmt,
                0,
                SQL_DIAG_NUMBER,
                (&mut number as *mut i32).cast(),
                -1,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(number, 1);

        // Step 13: record fields below 1 are SQL_ERROR; past the end is
        // SQL_NO_DATA; record 1 stays readable.
        for identifier in [SQL_DIAG_SQLSTATE, SQL_DIAG_MESSAGE_TEXT] {
            for rec_number in [0i16, -1] {
                let mut untouched = [0xFFFFu16; 8];
                let mut length: i16 = -7;
                assert_eq!(
                    get_diag_field_w(
                        SQL_HANDLE_STMT,
                        stmt,
                        rec_number,
                        identifier,
                        untouched.as_mut_ptr().cast(),
                        16,
                        &mut length,
                    ),
                    SQL_ERROR
                );
                assert_eq!(untouched, [0xFFFFu16; 8]);
                assert_eq!(length, -7);
            }
            let mut untouched = [0xFFFFu16; 8];
            let mut length: i16 = -7;
            assert_eq!(
                get_diag_field_w(
                    SQL_HANDLE_STMT,
                    stmt,
                    2,
                    identifier,
                    untouched.as_mut_ptr().cast(),
                    16,
                    &mut length,
                ),
                SQL_NO_DATA
            );
            assert_eq!(untouched, [0xFFFFu16; 8]);
            assert_eq!(length, -7);
        }
        let mut state = [0xFFFFu16; 6];
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_STMT,
                stmt,
                1,
                SQL_DIAG_SQLSTATE,
                state.as_mut_ptr().cast(),
                12,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            state,
            [
                b'4' as u16,
                b'2' as u16,
                b'S' as u16,
                b'0' as u16,
                b'2' as u16,
                0
            ]
        );

        // Step 14: an unsupported identifier is SQL_ERROR and posts no
        // HYC00/HY091 record.
        let mut untouched = [0xFFFFu16; 8];
        let mut length: i16 = -7;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_STMT,
                stmt,
                1,
                9999,
                untouched.as_mut_ptr().cast(),
                16,
                &mut length,
            ),
            SQL_ERROR
        );
        assert_eq!(untouched, [0xFFFFu16; 8]);
        assert_eq!(length, -7);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"42S02"
        );
        let mut number: i32 = -1;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_STMT,
                stmt,
                0,
                SQL_DIAG_NUMBER,
                (&mut number as *mut i32).cast(),
                -1,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(number, 1);
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_STMT,
                stmt,
                0,
                9999,
                untouched.as_mut_ptr().cast(),
                16,
                &mut length,
            ),
            SQL_ERROR
        );
        assert_eq!(untouched, [0xFFFFu16; 8]);
        assert_eq!(length, -7);

        // Step 15: ANSI and wide reads of the same HY092 record agree on the
        // text; the ANSI form reports byte counts, the wide form two bytes per
        // unit.
        assert_eq!(
            set_stmt_attr(stmt, SQL_ATTR_ROW_NUMBER, std::ptr::null_mut(), 0),
            SQL_ERROR
        );
        let expected_message = host_message(
            "Invalid attribute/option identifier: SQL_ATTR_ROW_NUMBER is a read-only attribute",
        );
        let expected_bytes = expected_message.len();
        let mut ansi_state = [0u8; 6];
        let mut ansi_length: i16 = -1;
        assert_eq!(
            get_diag_field(
                SQL_HANDLE_STMT,
                stmt,
                1,
                SQL_DIAG_SQLSTATE,
                ansi_state.as_mut_ptr().cast(),
                6,
                &mut ansi_length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(&ansi_state[..5], b"HY092");
        assert_eq!(ansi_state[5], 0);
        assert_eq!(ansi_length, 5);
        let mut ansi_message = [0u8; 128];
        let mut ansi_message_length: i16 = -1;
        assert_eq!(
            get_diag_field(
                SQL_HANDLE_STMT,
                stmt,
                1,
                SQL_DIAG_MESSAGE_TEXT,
                ansi_message.as_mut_ptr().cast(),
                128,
                &mut ansi_message_length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(ansi_message_length as usize, expected_bytes);
        assert_eq!(
            &ansi_message[..ansi_message_length as usize],
            expected_message.as_bytes()
        );

        let mut wide_state = [0xFFFFu16; 6];
        let mut wide_length: i16 = -1;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_STMT,
                stmt,
                1,
                SQL_DIAG_SQLSTATE,
                wide_state.as_mut_ptr().cast(),
                12,
                &mut wide_length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(wide_length, 10);
        for (index, byte) in ansi_state[..5].iter().enumerate() {
            assert_eq!(wide_state[index], u16::from(*byte));
        }
        assert_eq!(wide_state[5], 0);

        let mut wide_message = [0xFFFFu16; 128];
        let mut wide_length: i16 = -1;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_STMT,
                stmt,
                1,
                SQL_DIAG_MESSAGE_TEXT,
                wide_message.as_mut_ptr().cast(),
                256,
                &mut wide_length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(wide_length as usize, expected_bytes * 2);
        let ansi_units: Vec<u16> = ansi_message[..ansi_message_length as usize]
            .iter()
            .map(|byte| u16::from(*byte))
            .collect();
        assert_eq!(&wide_message[..ansi_units.len()], ansi_units.as_slice());
        assert_eq!(wide_message[ansi_units.len()], 0);

        // Step 16: the handle check precedes RecNumber; freed, mismatched, and
        // post-disconnect handles are SQL_INVALID_HANDLE with nothing written.
        let mut number: i32 = -1;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_STMT,
                std::ptr::null_mut(),
                0,
                SQL_DIAG_NUMBER,
                (&mut number as *mut i32).cast(),
                -1,
                std::ptr::null_mut(),
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(number, -1);

        let mut freed_stmt: SqlHandle = std::ptr::null_mut();
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut freed_stmt), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_STMT, freed_stmt), SQL_SUCCESS);
        let mut number: i32 = -1;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_STMT,
                freed_stmt,
                1,
                SQL_DIAG_NUMBER,
                (&mut number as *mut i32).cast(),
                -1,
                std::ptr::null_mut(),
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(number, -1);

        // An ENV token with the DBC handle type is a type mismatch.
        let mut number: i32 = -1;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_DBC,
                env,
                0,
                SQL_DIAG_NUMBER,
                (&mut number as *mut i32).cast(),
                -1,
                std::ptr::null_mut(),
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(number, -1);

        assert_eq!(free(SQL_HANDLE_DESC, desc), SQL_SUCCESS);
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        let mut number: i32 = -1;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_STMT,
                stmt,
                0,
                SQL_DIAG_NUMBER,
                (&mut number as *mut i32).cast(),
                -1,
                std::ptr::null_mut(),
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(number, -1);

        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }

    env_guard.remove("MOCK_SIDECAR_SQLSTATE");
    env_guard.remove("MOCK_SIDECAR_MESSAGE");
}

fn rec_ansi(
    get_diag_rec: GetDiagRecFn,
    handle_type: i16,
    handle: SqlHandle,
) -> (SqlReturn, String, i16) {
    let mut state = [0u8; 6];
    let mut native: i32 = 0;
    let mut message = [0u8; 512];
    let mut length: i16 = -1;
    // SAFETY: the buffers are sized and the handle is live.
    let rc = unsafe {
        get_diag_rec(
            handle_type,
            handle,
            1,
            state.as_mut_ptr(),
            &mut native,
            message.as_mut_ptr(),
            message.len() as i16,
            &mut length,
        )
    };
    let text = if rc == SQL_SUCCESS || rc == SQL_SUCCESS_WITH_INFO {
        String::from_utf8_lossy(&message[..length.max(0) as usize]).into_owned()
    } else {
        String::new()
    };
    (rc, text, length)
}

fn rec_wide(
    get_diag_rec_w: GetDiagRecWFn,
    handle_type: i16,
    handle: SqlHandle,
) -> (SqlReturn, String, i16) {
    let mut state = [0u16; 6];
    let mut native: i32 = 0;
    let mut message = [0u16; 512];
    let mut length: i16 = -1;
    // SAFETY: the buffers are sized and the handle is live.
    let rc = unsafe {
        get_diag_rec_w(
            handle_type,
            handle,
            1,
            state.as_mut_ptr(),
            &mut native,
            message.as_mut_ptr(),
            message.len() as i16,
            &mut length,
        )
    };
    let text = if rc == SQL_SUCCESS || rc == SQL_SUCCESS_WITH_INFO {
        let units = length.max(0) as usize;
        String::from_utf16_lossy(&message[..units])
    } else {
        String::new()
    };
    (rc, text, length)
}

fn dll_read_ansi(
    get_diag_field: GetDiagFieldFn,
    handle_type: i16,
    handle: SqlHandle,
    rec_number: i16,
    identifier: i16,
) -> (SqlReturn, String, i16) {
    let mut buffer = [0xAAu8; 256];
    let mut length: i16 = -1;
    // SAFETY: the buffer is sized for the field and the handle is live.
    let rc = unsafe {
        get_diag_field(
            handle_type,
            handle,
            rec_number,
            identifier,
            buffer.as_mut_ptr().cast(),
            buffer.len() as i16,
            &mut length,
        )
    };
    let text = if rc == SQL_SUCCESS || rc == SQL_SUCCESS_WITH_INFO {
        String::from_utf8_lossy(&buffer[..length.max(0) as usize]).into_owned()
    } else {
        String::new()
    };
    (rc, text, length)
}

fn dll_read_wide(
    get_diag_field_w: GetDiagFieldFn,
    handle_type: i16,
    handle: SqlHandle,
    rec_number: i16,
    identifier: i16,
) -> (SqlReturn, String, i16) {
    let mut buffer = [0xAAAAu16; 256];
    let mut length: i16 = -1;
    // SAFETY: the buffer is sized for the field and the handle is live.
    let rc = unsafe {
        get_diag_field_w(
            handle_type,
            handle,
            rec_number,
            identifier,
            buffer.as_mut_ptr().cast(),
            (buffer.len() * 2) as i16,
            &mut length,
        )
    };
    let text = if rc == SQL_SUCCESS || rc == SQL_SUCCESS_WITH_INFO {
        let units = (length.max(0) as usize) / 2;
        String::from_utf16_lossy(&buffer[..units])
    } else {
        String::new()
    };
    (rc, text, length)
}

fn dll_read_i32(
    get_diag_field: GetDiagFieldFn,
    handle_type: i16,
    handle: SqlHandle,
    rec_number: i16,
    identifier: i16,
) -> (SqlReturn, i32) {
    let mut value: i32 = -12345;
    // SAFETY: the buffer is sized for the SQLINTEGER field.
    let rc = unsafe {
        get_diag_field(
            handle_type,
            handle,
            rec_number,
            identifier,
            (&mut value as *mut i32).cast(),
            0,
            std::ptr::null_mut(),
        )
    };
    (rc, value)
}

fn dll_read_isize(
    get_diag_field: GetDiagFieldFn,
    handle_type: i16,
    handle: SqlHandle,
    rec_number: i16,
    identifier: i16,
) -> (SqlReturn, isize) {
    let mut value: isize = -12345;
    // SAFETY: the buffer is sized for the SQLLEN field.
    let rc = unsafe {
        get_diag_field(
            handle_type,
            handle,
            rec_number,
            identifier,
            (&mut value as *mut isize).cast(),
            0,
            std::ptr::null_mut(),
        )
    };
    (rc, value)
}

/// `SQLGetDiagField`/`SQLGetDiagFieldW` through the real DLL: the remaining
/// ODBC 3.5 record and header fields, the defined-but-undefined rule, the
/// server-name agreement with `SQLGetInfo(SQL_DATA_SOURCE_NAME)`, and the
/// ANSI/W byte rules for the new character fields.
#[test]
fn get_diag_field_record_fields_through_the_dll() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let _config = DriverConfigFixture::with_sidecar(mock.as_path());

    let env_guard = EnvGuard::new();
    // The sidecar reads these at spawn, before SQLAllocHandle(ENV).
    env_guard.set("MOCK_SIDECAR_SQLSTATE", "42S02");
    env_guard.set("MOCK_SIDECAR_MESSAGE", "ab😀cd");

    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let set_stmt_attr: Symbol<'_, SetAttrFn> =
        unsafe { library.get(b"SQLSetStmtAttr\0") }.expect("SQLSetStmtAttr");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let get_diag_field: Symbol<'_, GetDiagFieldFn> =
        unsafe { library.get(b"SQLGetDiagField\0") }.expect("SQLGetDiagField");
    let get_diag_field_w: Symbol<'_, GetDiagFieldFn> =
        unsafe { library.get(b"SQLGetDiagFieldW\0") }.expect("SQLGetDiagFieldW");
    let driver_connect_w: Symbol<'_, DriverConnectWFn> =
        unsafe { library.get(b"SQLDriverConnectW\0") }.expect("SQLDriverConnectW");
    let exec_direct_w: Symbol<'_, ExecDirectWFn> =
        unsafe { library.get(b"SQLExecDirectW\0") }.expect("SQLExecDirectW");
    let disconnect: Symbol<'_, DisconnectFn> =
        unsafe { library.get(b"SQLDisconnect\0") }.expect("SQLDisconnect");
    let get_info: Symbol<'_, GetInfoFn> =
        unsafe { library.get(b"SQLGetInfo\0") }.expect("SQLGetInfo");
    let get_info_w: Symbol<'_, GetInfoFn> =
        unsafe { library.get(b"SQLGetInfoW\0") }.expect("SQLGetInfoW");
    let get_functions: Symbol<'_, GetFunctionsFn> =
        unsafe { library.get(b"SQLGetFunctions\0") }.expect("SQLGetFunctions");
    let get_desc_field: Symbol<'_, GetDescFieldFn> =
        unsafe { library.get(b"SQLGetDescField\0") }.expect("SQLGetDescField");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut desc: SqlHandle = std::ptr::null_mut();

    // SAFETY: the driver owns whatever it allocates and we free it below.
    unsafe {
        // ENV HY024 record: subclass origin ISO 9075, empty names, and the
        // statement-only dynamic fields are SQL_ERROR.
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 99usize as *mut c_void, 0),
            SQL_ERROR
        );
        let (rc, text, length) = dll_read_ansi(
            *get_diag_field,
            SQL_HANDLE_ENV,
            env,
            1,
            SQL_DIAG_SUBCLASS_ORIGIN,
        );
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(text, "ISO 9075");
        assert_eq!(length, 8);
        let (rc, text, length) = dll_read_wide(
            *get_diag_field_w,
            SQL_HANDLE_ENV,
            env,
            1,
            SQL_DIAG_SUBCLASS_ORIGIN,
        );
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(text, "ISO 9075");
        assert_eq!(length, 16);
        // ADR 0035: an empty class_origin on a class-HY record derives
        // ISO 9075 (ANSI and W).
        let (rc, text, length) = dll_read_ansi(
            *get_diag_field,
            SQL_HANDLE_ENV,
            env,
            1,
            SQL_DIAG_CLASS_ORIGIN,
        );
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(text, "ISO 9075");
        assert_eq!(length, 8);
        let (rc, text, length) = dll_read_wide(
            *get_diag_field_w,
            SQL_HANDLE_ENV,
            env,
            1,
            SQL_DIAG_CLASS_ORIGIN,
        );
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(text, "ISO 9075");
        assert_eq!(length, 16);
        for identifier in [SQL_DIAG_CONNECTION_NAME, SQL_DIAG_SERVER_NAME] {
            let (rc, text, length) =
                dll_read_ansi(*get_diag_field, SQL_HANDLE_ENV, env, 1, identifier);
            assert_eq!(rc, SQL_SUCCESS, "identifier {identifier}");
            assert_eq!(text, "", "identifier {identifier}");
            assert_eq!(length, 0, "identifier {identifier}");
            let (rc, text, length) =
                dll_read_wide(*get_diag_field_w, SQL_HANDLE_ENV, env, 1, identifier);
            assert_eq!(rc, SQL_SUCCESS, "identifier {identifier}");
            assert_eq!(text, "", "identifier {identifier}");
            assert_eq!(length, 0, "identifier {identifier}");
        }
        for identifier in [SQL_DIAG_DYNAMIC_FUNCTION, SQL_DIAG_DYNAMIC_FUNCTION_CODE] {
            let mut buffer = [0xAAu8; 16];
            let mut length: i16 = -1;
            assert_eq!(
                get_diag_field(
                    SQL_HANDLE_ENV,
                    env,
                    0,
                    identifier,
                    buffer.as_mut_ptr().cast(),
                    buffer.len() as i16,
                    &mut length,
                ),
                SQL_ERROR,
                "identifier {identifier}"
            );
            assert_eq!(buffer, [0xAAu8; 16], "identifier {identifier}");
            assert_eq!(length, -1, "identifier {identifier}");
            assert_eq!(
                get_diag_field_w(
                    SQL_HANDLE_ENV,
                    env,
                    0,
                    identifier,
                    buffer.as_mut_ptr().cast(),
                    buffer.len() as i16,
                    &mut length,
                ),
                SQL_ERROR,
                "identifier {identifier}"
            );
            assert_eq!(buffer, [0xAAu8; 16], "identifier {identifier}");
            assert_eq!(length, -1, "identifier {identifier}");
        }

        // DBC 08003 record before connect: subclass origin ISO 9075 and empty
        // names on a never-connected DBC.
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_ERROR);
        assert!(stmt.is_null());
        let (rc, text, length) = dll_read_ansi(
            *get_diag_field,
            SQL_HANDLE_DBC,
            dbc,
            1,
            SQL_DIAG_SUBCLASS_ORIGIN,
        );
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(text, "ISO 9075");
        assert_eq!(length, 8);
        for identifier in [SQL_DIAG_CONNECTION_NAME, SQL_DIAG_SERVER_NAME] {
            let (rc, text, length) =
                dll_read_ansi(*get_diag_field, SQL_HANDLE_DBC, dbc, 1, identifier);
            assert_eq!(rc, SQL_SUCCESS, "identifier {identifier}");
            assert_eq!(text, "", "identifier {identifier}");
            assert_eq!(length, 0, "identifier {identifier}");
        }

        // SQLGetInfo/SQLGetInfoW(SQL_DATA_SOURCE_NAME) on a never-connected
        // DBC: host-owned, empty text, length 0.
        let mut info_never = [0xAAu8; 16];
        let mut info_never_length: i16 = -1;
        assert_eq!(
            get_info(
                dbc,
                SQL_DATA_SOURCE_NAME,
                info_never.as_mut_ptr().cast(),
                info_never.len() as i16,
                &mut info_never_length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(info_never_length, 0);
        assert_eq!(info_never[0], 0);
        let mut info_never_w = [0xAAAAu16; 16];
        let mut info_never_w_length: i16 = -1;
        assert_eq!(
            get_info_w(
                dbc,
                SQL_DATA_SOURCE_NAME,
                info_never_w.as_mut_ptr().cast(),
                (info_never_w.len() * 2) as i16,
                &mut info_never_w_length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(info_never_w_length, 0);
        assert_eq!(info_never_w[0], 0);

        // Connect with an explicit Server keyword; SQLGetInfo and
        // SQLGetInfoW(SQL_DATA_SOURCE_NAME) agree with SQL_DIAG_SERVER_NAME.
        let mut connect_text = wide("DSN=mock;Server=db.example;");
        let mut connect_output = [0u16; 256];
        let mut connect_output_length: i16 = 0;
        assert_eq!(
            driver_connect_w(
                dbc,
                std::ptr::null_mut(),
                connect_text.as_mut_ptr(),
                -3,
                connect_output.as_mut_ptr(),
                connect_output.len() as i16,
                &mut connect_output_length,
                SQL_DRIVER_NOPROMPT,
            ),
            SQL_SUCCESS
        );
        let mut info = [0u8; 64];
        let mut info_length: i16 = -1;
        assert_eq!(
            get_info(
                dbc,
                SQL_DATA_SOURCE_NAME,
                info.as_mut_ptr().cast(),
                info.len() as i16,
                &mut info_length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(info_length, 10);
        assert_eq!(&info[..10], b"db.example");
        let mut info_w = [0xFFFFu16; 64];
        let mut info_w_length: i16 = -1;
        assert_eq!(
            get_info_w(
                dbc,
                SQL_DATA_SOURCE_NAME,
                info_w.as_mut_ptr().cast(),
                (info_w.len() * 2) as i16,
                &mut info_w_length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(info_w_length, 20);
        let expected_server = wide("db.example");
        assert_eq!(&info_w[..expected_server.len()], expected_server.as_slice());

        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);
        assert_eq!(alloc(SQL_HANDLE_DESC, dbc, &mut desc), SQL_SUCCESS);

        // HY095 on the DBC: HY095 is in the reference's subclass list.
        let mut supported: u16 = 0;
        assert_eq!(get_functions(dbc, 9999, &mut supported), SQL_ERROR);
        let (rc, text, length) = dll_read_ansi(
            *get_diag_field,
            SQL_HANDLE_DBC,
            dbc,
            1,
            SQL_DIAG_SUBCLASS_ORIGIN,
        );
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(text, "ODBC 3.0");
        assert_eq!(length, 8);
        let (rc, text, length) = dll_read_wide(
            *get_diag_field_w,
            SQL_HANDLE_DBC,
            dbc,
            1,
            SQL_DIAG_SUBCLASS_ORIGIN,
        );
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(text, "ODBC 3.0");
        assert_eq!(length, 16);
        // ADR 0035: empty class_origin on the HY095 record derives ISO 9075.
        let (rc, text, length) = dll_read_ansi(
            *get_diag_field,
            SQL_HANDLE_DBC,
            dbc,
            1,
            SQL_DIAG_CLASS_ORIGIN,
        );
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(text, "ISO 9075");
        assert_eq!(length, 8);
        let (rc, text, length) = dll_read_wide(
            *get_diag_field_w,
            SQL_HANDLE_DBC,
            dbc,
            1,
            SQL_DIAG_CLASS_ORIGIN,
        );
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(text, "ISO 9075");
        assert_eq!(length, 16);

        // STMT 42S02 record: subclass origin ODBC 3.0, class origin ISO 9075,
        // connection name "mock", server name "db.example", Unknown dynamic
        // fields, unset row/column/cursor counts, and ROW_COUNT SQL_ERROR.
        let mut fail = wide("select 1 FAIL");
        assert_eq!(exec_direct_w(stmt, fail.as_mut_ptr(), -3), SQL_ERROR);
        let (rc, text, length) = dll_read_ansi(
            *get_diag_field,
            SQL_HANDLE_STMT,
            stmt,
            1,
            SQL_DIAG_SUBCLASS_ORIGIN,
        );
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(text, "ODBC 3.0");
        assert_eq!(length, 8);
        let (rc, text, length) = dll_read_wide(
            *get_diag_field_w,
            SQL_HANDLE_STMT,
            stmt,
            1,
            SQL_DIAG_SUBCLASS_ORIGIN,
        );
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(text, "ODBC 3.0");
        assert_eq!(length, 16);
        let (rc, text, length) = dll_read_ansi(
            *get_diag_field,
            SQL_HANDLE_STMT,
            stmt,
            1,
            SQL_DIAG_CLASS_ORIGIN,
        );
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(text, "ISO 9075");
        assert_eq!(length, 8);
        let (rc, text, length) = dll_read_ansi(
            *get_diag_field,
            SQL_HANDLE_STMT,
            stmt,
            1,
            SQL_DIAG_CONNECTION_NAME,
        );
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(text, "mock");
        assert_eq!(length, 4);
        let (rc, text, length) = dll_read_wide(
            *get_diag_field_w,
            SQL_HANDLE_STMT,
            stmt,
            1,
            SQL_DIAG_CONNECTION_NAME,
        );
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(text, "mock");
        assert_eq!(length, 8);
        let (rc, text, length) = dll_read_ansi(
            *get_diag_field,
            SQL_HANDLE_STMT,
            stmt,
            1,
            SQL_DIAG_SERVER_NAME,
        );
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(text, "db.example");
        assert_eq!(length, 10);
        let (rc, text, length) = dll_read_wide(
            *get_diag_field_w,
            SQL_HANDLE_STMT,
            stmt,
            1,
            SQL_DIAG_SERVER_NAME,
        );
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(text, "db.example");
        assert_eq!(length, 20);
        let (rc, text, length) = dll_read_ansi(
            *get_diag_field,
            SQL_HANDLE_STMT,
            stmt,
            0,
            SQL_DIAG_DYNAMIC_FUNCTION,
        );
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(text, "");
        assert_eq!(length, 0);
        let (rc, text, length) = dll_read_wide(
            *get_diag_field_w,
            SQL_HANDLE_STMT,
            stmt,
            0,
            SQL_DIAG_DYNAMIC_FUNCTION,
        );
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(text, "");
        assert_eq!(length, 0);
        let (rc, code) = dll_read_i32(
            *get_diag_field,
            SQL_HANDLE_STMT,
            stmt,
            0,
            SQL_DIAG_DYNAMIC_FUNCTION_CODE,
        );
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(code, SQL_DIAG_UNKNOWN_STATEMENT);
        let (rc, code) = dll_read_i32(
            *get_diag_field_w,
            SQL_HANDLE_STMT,
            stmt,
            0,
            SQL_DIAG_DYNAMIC_FUNCTION_CODE,
        );
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(code, SQL_DIAG_UNKNOWN_STATEMENT);
        let (rc, row) = dll_read_isize(
            *get_diag_field,
            SQL_HANDLE_STMT,
            stmt,
            1,
            SQL_DIAG_ROW_NUMBER,
        );
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(row, -1);
        let (rc, column) = dll_read_i32(
            *get_diag_field,
            SQL_HANDLE_STMT,
            stmt,
            1,
            SQL_DIAG_COLUMN_NUMBER,
        );
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(column, -1);
        let (rc, cursor_rows) = dll_read_isize(
            *get_diag_field,
            SQL_HANDLE_STMT,
            stmt,
            0,
            SQL_DIAG_CURSOR_ROW_COUNT,
        );
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(cursor_rows, -1);
        let mut row_count: isize = -12345;
        assert_eq!(
            get_diag_field(
                SQL_HANDLE_STMT,
                stmt,
                0,
                SQL_DIAG_ROW_COUNT,
                (&mut row_count as *mut isize).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_ERROR
        );
        assert_eq!(row_count, -12345);

        // HY092 on the STMT: HY092 is not in the subclass list.
        assert_eq!(
            set_stmt_attr(stmt, SQL_ATTR_ROW_NUMBER, std::ptr::null_mut(), 0),
            SQL_ERROR
        );
        let (rc, text, length) = dll_read_ansi(
            *get_diag_field,
            SQL_HANDLE_STMT,
            stmt,
            1,
            SQL_DIAG_SUBCLASS_ORIGIN,
        );
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(text, "ISO 9075");
        assert_eq!(length, 8);
        // ADR 0035: empty class_origin on the HY092 record derives ISO 9075.
        let (rc, text, length) = dll_read_ansi(
            *get_diag_field,
            SQL_HANDLE_STMT,
            stmt,
            1,
            SQL_DIAG_CLASS_ORIGIN,
        );
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(text, "ISO 9075");
        assert_eq!(length, 8);
        let (rc, text, length) = dll_read_wide(
            *get_diag_field_w,
            SQL_HANDLE_STMT,
            stmt,
            1,
            SQL_DIAG_CLASS_ORIGIN,
        );
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(text, "ISO 9075");
        assert_eq!(length, 16);

        // DESC HY091 record: the explicit descriptor inherits the connection's
        // name and server name.
        let mut desc_buffer = [0xAAu8; 64];
        let mut desc_length: i32 = -1;
        assert_eq!(
            get_desc_field(
                desc,
                0,
                9999,
                desc_buffer.as_mut_ptr().cast(),
                desc_buffer.len() as i32,
                &mut desc_length,
            ),
            SQL_ERROR
        );
        let (rc, text, length) = dll_read_ansi(
            *get_diag_field,
            SQL_HANDLE_DESC,
            desc,
            1,
            SQL_DIAG_CONNECTION_NAME,
        );
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(text, "mock");
        assert_eq!(length, 4);
        let (rc, text, length) = dll_read_ansi(
            *get_diag_field,
            SQL_HANDLE_DESC,
            desc,
            1,
            SQL_DIAG_SERVER_NAME,
        );
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(text, "db.example");
        assert_eq!(length, 10);

        // Re-record 42S02 on the STMT for the truncation and buffer checks.
        assert_eq!(exec_direct_w(stmt, fail.as_mut_ptr(), -3), SQL_ERROR);

        // Truncation: ANSI "mock" with 4 bytes, W "mock" with 4 and 6 bytes.
        let mut ansi = [0xAAu8; 4];
        let mut length: i16 = -1;
        assert_eq!(
            get_diag_field(
                SQL_HANDLE_STMT,
                stmt,
                1,
                SQL_DIAG_CONNECTION_NAME,
                ansi.as_mut_ptr().cast(),
                ansi.len() as i16,
                &mut length,
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(&ansi[..3], b"moc");
        assert_eq!(ansi[3], 0);
        assert_eq!(length, 4);
        let mut wide_buffer = [0xAAAAu16; 2];
        let mut length: i16 = -1;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_STMT,
                stmt,
                1,
                SQL_DIAG_CONNECTION_NAME,
                wide_buffer.as_mut_ptr().cast(),
                4,
                &mut length,
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(wide_buffer[0], u16::from(b'm'));
        assert_eq!(wide_buffer[1], 0);
        assert_eq!(length, 8);
        let mut wide_buffer = [0xAAAAu16; 3];
        let mut length: i16 = -1;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_STMT,
                stmt,
                1,
                SQL_DIAG_CONNECTION_NAME,
                wide_buffer.as_mut_ptr().cast(),
                6,
                &mut length,
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(wide_buffer[0], u16::from(b'm'));
        assert_eq!(wide_buffer[1], u16::from(b'o'));
        assert_eq!(wide_buffer[2], 0);
        assert_eq!(length, 8);
        let mut ansi = [0xAAu8; 4];
        let mut length: i16 = -1;
        assert_eq!(
            get_diag_field(
                SQL_HANDLE_STMT,
                stmt,
                1,
                SQL_DIAG_SUBCLASS_ORIGIN,
                ansi.as_mut_ptr().cast(),
                ansi.len() as i16,
                &mut length,
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(&ansi[..3], b"ODB");
        assert_eq!(ansi[3], 0);
        assert_eq!(length, 8);
        let mut wide_buffer = [0xAAAAu16; 2];
        let mut length: i16 = -1;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_STMT,
                stmt,
                1,
                SQL_DIAG_SUBCLASS_ORIGIN,
                wide_buffer.as_mut_ptr().cast(),
                4,
                &mut length,
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(wide_buffer[0], u16::from(b'O'));
        assert_eq!(wide_buffer[1], 0);
        assert_eq!(length, 16);
        let mut ansi = [0xAAu8; 6];
        let mut length: i16 = -1;
        assert_eq!(
            get_diag_field(
                SQL_HANDLE_STMT,
                stmt,
                1,
                SQL_DIAG_SERVER_NAME,
                ansi.as_mut_ptr().cast(),
                ansi.len() as i16,
                &mut length,
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(&ansi[..5], b"db.ex");
        assert_eq!(ansi[5], 0);
        assert_eq!(length, 10);
        let mut wide_buffer = [0xAAAAu16; 3];
        let mut length: i16 = -1;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_STMT,
                stmt,
                1,
                SQL_DIAG_SERVER_NAME,
                wide_buffer.as_mut_ptr().cast(),
                6,
                &mut length,
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(wide_buffer[0], u16::from(b'd'));
        assert_eq!(wide_buffer[1], u16::from(b'b'));
        assert_eq!(wide_buffer[2], 0);
        assert_eq!(length, 20);
        let (rc, number) = dll_read_i32(*get_diag_field, SQL_HANDLE_STMT, stmt, 0, SQL_DIAG_NUMBER);
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(number, 1);
        assert_eq!(
            get_diag_rec(
                SQL_HANDLE_STMT,
                stmt,
                2,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_NO_DATA
        );

        // Negative and odd character buffer lengths are SQL_ERROR with nothing
        // written and no record posted.
        for identifier in [
            SQL_DIAG_SUBCLASS_ORIGIN,
            SQL_DIAG_CONNECTION_NAME,
            SQL_DIAG_SERVER_NAME,
        ] {
            let mut ansi = [0xAAu8; 16];
            let mut length: i16 = -1;
            assert_eq!(
                get_diag_field(
                    SQL_HANDLE_STMT,
                    stmt,
                    1,
                    identifier,
                    ansi.as_mut_ptr().cast(),
                    -1,
                    &mut length,
                ),
                SQL_ERROR,
                "identifier {identifier}"
            );
            assert_eq!(ansi, [0xAAu8; 16], "identifier {identifier}");
            assert_eq!(length, -1, "identifier {identifier}");
            let mut wide_buffer = [0xAAAAu16; 8];
            let mut length: i16 = -1;
            assert_eq!(
                get_diag_field_w(
                    SQL_HANDLE_STMT,
                    stmt,
                    1,
                    identifier,
                    wide_buffer.as_mut_ptr().cast(),
                    -1,
                    &mut length,
                ),
                SQL_ERROR,
                "identifier {identifier}"
            );
            assert_eq!(wide_buffer, [0xAAAAu16; 8], "identifier {identifier}");
            assert_eq!(length, -1, "identifier {identifier}");
            let mut wide_buffer = [0xAAAAu16; 8];
            let mut length: i16 = -1;
            assert_eq!(
                get_diag_field_w(
                    SQL_HANDLE_STMT,
                    stmt,
                    1,
                    identifier,
                    wide_buffer.as_mut_ptr().cast(),
                    7,
                    &mut length,
                ),
                SQL_ERROR,
                "identifier {identifier}"
            );
            assert_eq!(wide_buffer, [0xAAAAu16; 8], "identifier {identifier}");
            assert_eq!(length, -1, "identifier {identifier}");
        }
        let (rc, number) = dll_read_i32(*get_diag_field, SQL_HANDLE_STMT, stmt, 0, SQL_DIAG_NUMBER);
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(number, 1);

        // Null pointer and zero length: the full byte count is still reported.
        let mut length: i16 = -1;
        assert_eq!(
            get_diag_field(
                SQL_HANDLE_STMT,
                stmt,
                1,
                SQL_DIAG_CONNECTION_NAME,
                std::ptr::null_mut(),
                64,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(length, 4);
        let mut ansi = [0xAAu8; 16];
        let mut length: i16 = -1;
        assert_eq!(
            get_diag_field(
                SQL_HANDLE_STMT,
                stmt,
                1,
                SQL_DIAG_CONNECTION_NAME,
                ansi.as_mut_ptr().cast(),
                0,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(ansi, [0xAAu8; 16]);
        assert_eq!(length, 4);
        let mut length: i16 = -1;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_STMT,
                stmt,
                1,
                SQL_DIAG_CONNECTION_NAME,
                std::ptr::null_mut(),
                64,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(length, 8);
        let mut wide_buffer = [0xAAAAu16; 8];
        let mut length: i16 = -1;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_STMT,
                stmt,
                1,
                SQL_DIAG_CONNECTION_NAME,
                wide_buffer.as_mut_ptr().cast(),
                0,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(wide_buffer, [0xAAAAu16; 8]);
        assert_eq!(length, 8);
        let mut length: i16 = -1;
        assert_eq!(
            get_diag_field(
                SQL_HANDLE_STMT,
                stmt,
                0,
                SQL_DIAG_DYNAMIC_FUNCTION,
                std::ptr::null_mut(),
                8,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(length, 0);
        let mut ansi = [0xAAu8; 8];
        let mut length: i16 = -1;
        assert_eq!(
            get_diag_field(
                SQL_HANDLE_STMT,
                stmt,
                0,
                SQL_DIAG_DYNAMIC_FUNCTION,
                ansi.as_mut_ptr().cast(),
                0,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(ansi, [0xAAu8; 8]);
        assert_eq!(length, 0);
        assert_eq!(
            get_diag_field(
                SQL_HANDLE_STMT,
                stmt,
                0,
                SQL_DIAG_DYNAMIC_FUNCTION_CODE,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_ERROR
        );

        // Defined-but-undefined on a fresh STMT with no records.
        let mut fresh_stmt: SqlHandle = std::ptr::null_mut();
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut fresh_stmt), SQL_SUCCESS);
        let (rc, text, length) = dll_read_ansi(
            *get_diag_field,
            SQL_HANDLE_STMT,
            fresh_stmt,
            0,
            SQL_DIAG_DYNAMIC_FUNCTION,
        );
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(text, "");
        assert_eq!(length, 0);
        let (rc, code) = dll_read_i32(
            *get_diag_field,
            SQL_HANDLE_STMT,
            fresh_stmt,
            0,
            SQL_DIAG_DYNAMIC_FUNCTION_CODE,
        );
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(code, SQL_DIAG_UNKNOWN_STATEMENT);
        let (rc, cursor_rows) = dll_read_isize(
            *get_diag_field,
            SQL_HANDLE_STMT,
            fresh_stmt,
            0,
            SQL_DIAG_CURSOR_ROW_COUNT,
        );
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(cursor_rows, -1);
        let mut row_count: isize = -12345;
        assert_eq!(
            get_diag_field(
                SQL_HANDLE_STMT,
                fresh_stmt,
                0,
                SQL_DIAG_ROW_COUNT,
                (&mut row_count as *mut isize).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_ERROR
        );
        assert_eq!(row_count, -12345);
        let mut untouched = [0xAAu8; 16];
        let mut length: i16 = -1;
        assert_eq!(
            get_diag_field(
                SQL_HANDLE_STMT,
                fresh_stmt,
                0,
                9999,
                untouched.as_mut_ptr().cast(),
                untouched.len() as i16,
                &mut length,
            ),
            SQL_ERROR
        );
        assert_eq!(untouched, [0xAAu8; 16]);
        assert_eq!(length, -1);
        let (rc, number) = dll_read_i32(
            *get_diag_field,
            SQL_HANDLE_STMT,
            fresh_stmt,
            0,
            SQL_DIAG_NUMBER,
        );
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(number, 0);
        let mut untouched = [0xAAu8; 16];
        let mut length: i16 = -1;
        assert_eq!(
            get_diag_field(
                SQL_HANDLE_STMT,
                fresh_stmt,
                1,
                SQL_DIAG_SUBCLASS_ORIGIN,
                untouched.as_mut_ptr().cast(),
                untouched.len() as i16,
                &mut length,
            ),
            SQL_NO_DATA
        );
        assert_eq!(untouched, [0xAAu8; 16]);
        assert_eq!(length, -1);
        assert_eq!(free(SQL_HANDLE_STMT, fresh_stmt), SQL_SUCCESS);

        // ANSI/W parity on the STMT 42S02 record.
        for identifier in [
            SQL_DIAG_SUBCLASS_ORIGIN,
            SQL_DIAG_CONNECTION_NAME,
            SQL_DIAG_SERVER_NAME,
        ] {
            let (ansi_rc, ansi_text, ansi_length) =
                dll_read_ansi(*get_diag_field, SQL_HANDLE_STMT, stmt, 1, identifier);
            let (wide_rc, wide_text, wide_length) =
                dll_read_wide(*get_diag_field_w, SQL_HANDLE_STMT, stmt, 1, identifier);
            assert_eq!(ansi_rc, SQL_SUCCESS, "identifier {identifier}");
            assert_eq!(wide_rc, SQL_SUCCESS, "identifier {identifier}");
            assert_eq!(ansi_text, wide_text, "identifier {identifier}");
            assert_eq!(wide_length, ansi_length * 2, "identifier {identifier}");
        }

        assert_eq!(free(SQL_HANDLE_DESC, desc), SQL_SUCCESS);
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        // After a later disconnect SQLGetInfo/SQLGetInfoW(SQL_DATA_SOURCE_NAME)
        // is 08003 (the host-owned rule), while SQL_DIAG_SERVER_NAME stays
        // readable from the stored identity.
        let mut info_after = [0xAAu8; 16];
        let mut info_after_length: i16 = -1;
        assert_eq!(
            get_info(
                dbc,
                SQL_DATA_SOURCE_NAME,
                info_after.as_mut_ptr().cast(),
                info_after.len() as i16,
                &mut info_after_length,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"08003"
        );
        let mut info_after_w = [0xAAAAu16; 16];
        let mut info_after_w_length: i16 = -1;
        assert_eq!(
            get_info_w(
                dbc,
                SQL_DATA_SOURCE_NAME,
                info_after_w.as_mut_ptr().cast(),
                (info_after_w.len() * 2) as i16,
                &mut info_after_w_length,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"08003"
        );
        let (rc, text, length) = dll_read_ansi(
            *get_diag_field,
            SQL_HANDLE_DBC,
            dbc,
            1,
            SQL_DIAG_SERVER_NAME,
        );
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(text, "db.example");
        assert_eq!(length, 10);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }

    env_guard.remove("MOCK_SIDECAR_SQLSTATE");
    env_guard.remove("MOCK_SIDECAR_MESSAGE");
}

/// The Windows Driver Manager's diagnostic copy sequence on a failed
/// `SQLDriverConnectW`: two `SQLGetDiagRecW` calls and `SQLGetDiagFieldW` for
/// identifiers 8, 9, 10, and 11 must all succeed, or the DM discards the
/// record and the application sees `SQL_NO_DATA`.
#[test]
fn failed_driver_connect_w_answers_the_dm_copy_sequence() {
    with_mock_env("auth-reject", &[], |library| {
        // SAFETY: symbols resolved with the signatures the driver exports.
        let driver_connect_w: Symbol<'_, DriverConnectWFn> =
            unsafe { library.get(b"SQLDriverConnectW\0") }.expect("SQLDriverConnectW");
        let get_diag_rec_w: Symbol<'_, GetDiagRecWFn> =
            unsafe { library.get(b"SQLGetDiagRecW\0") }.expect("SQLGetDiagRecW");
        let get_diag_field_w: Symbol<'_, GetDiagFieldFn> =
            unsafe { library.get(b"SQLGetDiagFieldW\0") }.expect("SQLGetDiagFieldW");

        let handles = alloc_pair(library);
        let mut input = wide("DSN=mock;UID=user;PWD=password");
        // SAFETY: the input is NUL-terminated and the handle is live.
        assert_eq!(
            unsafe {
                driver_connect_w(
                    handles.dbc,
                    std::ptr::null_mut(),
                    input.as_mut_ptr(),
                    -3,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    SQL_DRIVER_NOPROMPT,
                )
            },
            SQL_ERROR
        );

        // SAFETY: the buffers are sized for each call and the handle is live.
        unsafe {
            // 1. SQLGetDiagRecW(DBC, rec=1, sqlstate, NULL, NULL, 0, len).
            let mut state = [0xFFFFu16; 6];
            let mut length: i16 = -1;
            assert_eq!(
                get_diag_rec_w(
                    SQL_HANDLE_DBC,
                    handles.dbc,
                    1,
                    state.as_mut_ptr(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    0,
                    &mut length,
                ),
                SQL_SUCCESS
            );
            assert_eq!(
                state,
                [
                    b'2' as u16,
                    b'8' as u16,
                    b'0' as u16,
                    b'0' as u16,
                    b'0' as u16,
                    0
                ]
            );
            assert_eq!(length, 73);

            // 2. SQLGetDiagRecW(DBC, rec=1, NULL, native, msg, 121, len).
            let mut native: i32 = -1;
            let mut message = [0xFFFFu16; 121];
            let mut length: i16 = -1;
            assert_eq!(
                get_diag_rec_w(
                    SQL_HANDLE_DBC,
                    handles.dbc,
                    1,
                    std::ptr::null_mut(),
                    &mut native,
                    message.as_mut_ptr(),
                    message.len() as i16,
                    &mut length,
                ),
                SQL_SUCCESS
            );
            assert_eq!(native, 0);
            assert_eq!(length, 73);
            let expected = wide(&host_message(
                "the sidecar rejected the authentication material",
            ));
            assert_eq!(expected.len(), 74);
            assert_eq!(&message[..expected.len()], expected.as_slice());

            // 3-6. SQLGetDiagFieldW ids 8, 9, 10, and 11.
            let (rc, text, length) = dll_read_wide(
                *get_diag_field_w,
                SQL_HANDLE_DBC,
                handles.dbc,
                1,
                SQL_DIAG_CLASS_ORIGIN,
            );
            assert_eq!(rc, SQL_SUCCESS);
            assert_eq!(text, "ISO 9075");
            assert_eq!(length, 16);
            let (rc, text, length) = dll_read_wide(
                *get_diag_field_w,
                SQL_HANDLE_DBC,
                handles.dbc,
                1,
                SQL_DIAG_SUBCLASS_ORIGIN,
            );
            assert_eq!(rc, SQL_SUCCESS);
            assert_eq!(text, "ISO 9075");
            assert_eq!(length, 16);
            let (rc, text, length) = dll_read_wide(
                *get_diag_field_w,
                SQL_HANDLE_DBC,
                handles.dbc,
                1,
                SQL_DIAG_CONNECTION_NAME,
            );
            assert_eq!(rc, SQL_SUCCESS);
            assert_eq!(text, "mock");
            assert_eq!(length, 8);
            let (rc, text, length) = dll_read_wide(
                *get_diag_field_w,
                SQL_HANDLE_DBC,
                handles.dbc,
                1,
                SQL_DIAG_SERVER_NAME,
            );
            assert_eq!(rc, SQL_SUCCESS);
            assert_eq!(text, "");
            assert_eq!(length, 0);
        }

        free_pair(library, &handles);
    });
}

/// Invalid sidecar SQLSTATEs are replaced by `HY000` on an error record and
/// the rejected raw value is appended to the message; ANSI and wide reads
/// return all five bytes plus NUL and the host prefix.
#[test]
fn diag_rec_sanitizes_invalid_sidecar_sqlstates() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let _config = DriverConfigFixture::with_sidecar(mock.as_path());
    let env_guard = EnvGuard::new();
    env_guard.set("MOCK_SIDECAR_MODE", "exec-fail");
    env_guard.set("MOCK_SIDECAR_MESSAGE", "sanitize failure");

    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let exec_direct: Symbol<'_, ExecDirectFn> =
        unsafe { library.get(b"SQLExecDirect\0") }.expect("SQLExecDirect");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let get_diag_rec_w: Symbol<'_, GetDiagRecWFn> =
        unsafe { library.get(b"SQLGetDiagRecW\0") }.expect("SQLGetDiagRecW");

    for raw_state in ["bad", "01004"] {
        env_guard.set("MOCK_SIDECAR_SQLSTATE", raw_state);
        let handles = alloc_pair(&library);
        assert_eq!(
            driver_connect(&library, handles.dbc, "DSN=mock"),
            SQL_SUCCESS
        );
        let mut stmt: SqlHandle = std::ptr::null_mut();
        // SAFETY: the output pointer is writable and the connection is live.
        assert_eq!(
            unsafe { alloc(SQL_HANDLE_STMT, handles.dbc, &mut stmt) },
            SQL_SUCCESS
        );
        let mut query = b"select 1\0".to_vec();
        // SAFETY: the query is NUL-terminated and the statement is live.
        assert_eq!(
            unsafe { exec_direct(stmt, query.as_mut_ptr(), -3) },
            SQL_ERROR
        );

        let stored = format!("sanitize failure (raw SQLSTATE: {raw_state})");
        let expected = host_message(&stored);

        // SAFETY: the buffers are sized and the handle is live.
        unsafe {
            let mut state = [0u8; 6];
            let mut native_error: i32 = -1;
            let mut message = [0u8; 256];
            let mut length: i16 = -1;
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
            assert_eq!(state, *b"HY000\0");
            assert_eq!(native_error, 0);
            assert_eq!(length as usize, expected.len());
            assert_eq!(&message[..expected.len()], expected.as_bytes());
            assert_eq!(message[expected.len()], 0);

            let expected_units: Vec<u16> = expected.encode_utf16().collect();
            let mut wide_state = [0xFFFFu16; 6];
            let mut wide_native: i32 = -1;
            let mut wide_message = [0xFFFFu16; 256];
            let mut wide_length: i16 = -1;
            assert_eq!(
                get_diag_rec_w(
                    SQL_HANDLE_STMT,
                    stmt,
                    1,
                    wide_state.as_mut_ptr(),
                    &mut wide_native,
                    wide_message.as_mut_ptr(),
                    wide_message.len() as i16,
                    &mut wide_length,
                ),
                SQL_SUCCESS
            );
            assert_eq!(
                wide_state,
                [
                    b'H' as u16,
                    b'Y' as u16,
                    b'0' as u16,
                    b'0' as u16,
                    b'0' as u16,
                    0
                ]
            );
            assert_eq!(wide_native, 0);
            assert_eq!(wide_length as usize, expected_units.len());
            assert_eq!(
                &wide_message[..expected_units.len()],
                expected_units.as_slice()
            );
            assert_eq!(wide_message[expected_units.len()], 0);

            assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        }
        free_pair(&library, &handles);
    }

    env_guard.remove("MOCK_SIDECAR_SQLSTATE");
    env_guard.remove("MOCK_SIDECAR_MESSAGE");
    env_guard.remove("MOCK_SIDECAR_MODE");
}

/// The composed message prefix is host-only for host records (including ENV and
/// DESC) and gains `[<SQL_DBMS_NAME>]` for sidecar records on DBC and STMT once
/// `SQLGetInfo(SQL_DBMS_NAME)` caches the name; state and origin fields stay
/// unprefixed.
#[test]
fn diag_message_prefix_through_the_dll() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let _config = DriverConfigFixture::with_sidecar(mock.as_path());
    let env_guard = EnvGuard::new();
    env_guard.set("MOCK_SIDECAR_MODE", "exec-fail");
    env_guard.set("MOCK_SIDECAR_SQLSTATE", "42S02");
    env_guard.set("MOCK_SIDECAR_MESSAGE", "sidecar failure");

    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let set_stmt_attr: Symbol<'_, SetAttrFn> =
        unsafe { library.get(b"SQLSetStmtAttr\0") }.expect("SQLSetStmtAttr");
    let set_connect_attr: Symbol<'_, SetAttrFn> =
        unsafe { library.get(b"SQLSetConnectAttr\0") }.expect("SQLSetConnectAttr");
    let exec_direct: Symbol<'_, ExecDirectFn> =
        unsafe { library.get(b"SQLExecDirect\0") }.expect("SQLExecDirect");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let get_diag_rec_w: Symbol<'_, GetDiagRecWFn> =
        unsafe { library.get(b"SQLGetDiagRecW\0") }.expect("SQLGetDiagRecW");
    let get_diag_field: Symbol<'_, GetDiagFieldFn> =
        unsafe { library.get(b"SQLGetDiagField\0") }.expect("SQLGetDiagField");
    let get_diag_field_w: Symbol<'_, GetDiagFieldFn> =
        unsafe { library.get(b"SQLGetDiagFieldW\0") }.expect("SQLGetDiagFieldW");
    let get_info: Symbol<'_, GetInfoFn> =
        unsafe { library.get(b"SQLGetInfo\0") }.expect("SQLGetInfo");
    let get_desc_field: Symbol<'_, GetDescFieldFn> =
        unsafe { library.get(b"SQLGetDescField\0") }.expect("SQLGetDescField");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut desc: SqlHandle = std::ptr::null_mut();

    // SAFETY: the driver owns whatever it allocates and we free it below.
    unsafe {
        // ENV host record: the prefix is the two-element host form.
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 99usize as *mut c_void, 0),
            SQL_ERROR
        );
        let env_message = host_message("Invalid value 99 for SQL_ATTR_ODBC_VERSION");
        let (rc, text, length) = rec_ansi(*get_diag_rec, SQL_HANDLE_ENV, env);
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(text, env_message);
        assert_eq!(length as usize, env_message.len());

        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);
        assert_eq!(driver_connect(&library, dbc, "DSN=mock"), SQL_SUCCESS);
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);
        assert_eq!(alloc(SQL_HANDLE_DESC, dbc, &mut desc), SQL_SUCCESS);

        // STMT host record: HOST prefix, ANSI and wide.
        assert_eq!(
            set_stmt_attr(stmt, SQL_ATTR_ROW_NUMBER, std::ptr::null_mut(), 0),
            SQL_ERROR
        );
        let stmt_host = host_message(
            "Invalid attribute/option identifier: SQL_ATTR_ROW_NUMBER is a read-only attribute",
        );
        let (rc, text, length) = rec_ansi(*get_diag_rec, SQL_HANDLE_STMT, stmt);
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(text, stmt_host);
        assert_eq!(length as usize, stmt_host.len());
        let (rc, text, length) = rec_wide(*get_diag_rec_w, SQL_HANDLE_STMT, stmt);
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(text, stmt_host);
        assert_eq!(length as usize, stmt_host.len());

        // DESC host record: HOST prefix, ANSI and id 6.
        let mut desc_buffer = [0xAAu8; 64];
        let mut desc_length: i32 = -1;
        assert_eq!(
            get_desc_field(
                desc,
                0,
                9999,
                desc_buffer.as_mut_ptr().cast(),
                desc_buffer.len() as i32,
                &mut desc_length,
            ),
            SQL_ERROR
        );
        let desc_host = host_message("Invalid descriptor field identifier");
        let (rc, text, length) = rec_ansi(*get_diag_rec, SQL_HANDLE_DESC, desc);
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(text, desc_host);
        assert_eq!(length as usize, desc_host.len());
        let (rc, text, length) = dll_read_ansi(
            *get_diag_field,
            SQL_HANDLE_DESC,
            desc,
            1,
            SQL_DIAG_MESSAGE_TEXT,
        );
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(text, desc_host);
        assert_eq!(length as usize, desc_host.len());

        // DBC sidecar record before the DBMS name is cached: HOST prefix.
        assert_eq!(
            set_connect_attr(dbc, 9999, std::ptr::dangling_mut::<c_void>(), 0),
            SQL_ERROR
        );
        let dbc_before = host_message("invalid attribute/option identifier");
        let (rc, text, length) = rec_ansi(*get_diag_rec, SQL_HANDLE_DBC, dbc);
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(text, dbc_before);
        assert_eq!(length as usize, dbc_before.len());
        let (rc, text, length) = rec_wide(*get_diag_rec_w, SQL_HANDLE_DBC, dbc);
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(text, dbc_before);
        assert_eq!(length as usize, dbc_before.len());
        let (rc, text, length) = dll_read_ansi(
            *get_diag_field,
            SQL_HANDLE_DBC,
            dbc,
            1,
            SQL_DIAG_MESSAGE_TEXT,
        );
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(text, dbc_before);
        assert_eq!(length as usize, dbc_before.len());
        let (rc, text, length) = dll_read_wide(
            *get_diag_field_w,
            SQL_HANDLE_DBC,
            dbc,
            1,
            SQL_DIAG_MESSAGE_TEXT,
        );
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(text, dbc_before);
        assert_eq!(length as usize, dbc_before.len() * 2);

        // State, origin, and name fields are unprefixed.
        let (rc, text, length) =
            dll_read_ansi(*get_diag_field, SQL_HANDLE_DBC, dbc, 1, SQL_DIAG_SQLSTATE);
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(text, "HY092");
        assert_eq!(length, 5);
        let (rc, text, length) = dll_read_ansi(
            *get_diag_field,
            SQL_HANDLE_DBC,
            dbc,
            1,
            SQL_DIAG_CLASS_ORIGIN,
        );
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(text, "ISO 9075");
        assert_eq!(length, 8);
        let (rc, text, length) = dll_read_ansi(
            *get_diag_field,
            SQL_HANDLE_DBC,
            dbc,
            1,
            SQL_DIAG_SUBCLASS_ORIGIN,
        );
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(text, "ISO 9075");
        assert_eq!(length, 8);
        let (rc, text, length) = dll_read_ansi(
            *get_diag_field,
            SQL_HANDLE_DBC,
            dbc,
            1,
            SQL_DIAG_CONNECTION_NAME,
        );
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(text, "mock");
        assert_eq!(length, 4);

        // STMT sidecar record before the cache: HOST prefix.
        let mut query = b"select 1\0".to_vec();
        assert_eq!(exec_direct(stmt, query.as_mut_ptr(), -3), SQL_ERROR);
        let stmt_before = host_message("sidecar failure");
        let (rc, text, length) = rec_ansi(*get_diag_rec, SQL_HANDLE_STMT, stmt);
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(text, stmt_before);
        assert_eq!(length as usize, stmt_before.len());
        let (rc, text, length) = rec_wide(*get_diag_rec_w, SQL_HANDLE_STMT, stmt);
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(text, stmt_before);
        assert_eq!(length as usize, stmt_before.len());
        let (rc, text, length) = dll_read_ansi(
            *get_diag_field,
            SQL_HANDLE_STMT,
            stmt,
            1,
            SQL_DIAG_MESSAGE_TEXT,
        );
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(text, stmt_before);
        assert_eq!(length as usize, stmt_before.len());
        let (rc, text, length) = dll_read_wide(
            *get_diag_field_w,
            SQL_HANDLE_STMT,
            stmt,
            1,
            SQL_DIAG_MESSAGE_TEXT,
        );
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(text, stmt_before);
        assert_eq!(length as usize, stmt_before.len() * 2);

        // Cache SQL_DBMS_NAME; the previously posted STMT record now reads with
        // the three-element sidecar prefix.
        let mut info = [0u8; 64];
        let mut info_length: i16 = -1;
        assert_eq!(
            get_info(
                dbc,
                SQL_DBMS_NAME,
                info.as_mut_ptr().cast(),
                info.len() as i16,
                &mut info_length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(&info[..info_length as usize], b"Microsoft SQL Server");

        let dbms = "Microsoft SQL Server";
        let stmt_after = format!("{HOST_PREFIX}[{dbms}]sidecar failure");
        let (rc, text, length) = rec_ansi(*get_diag_rec, SQL_HANDLE_STMT, stmt);
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(text, stmt_after);
        assert_eq!(length as usize, stmt_after.len());
        let (rc, text, length) = rec_wide(*get_diag_rec_w, SQL_HANDLE_STMT, stmt);
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(text, stmt_after);
        assert_eq!(length as usize, stmt_after.len());
        let (rc, text, length) = dll_read_ansi(
            *get_diag_field,
            SQL_HANDLE_STMT,
            stmt,
            1,
            SQL_DIAG_MESSAGE_TEXT,
        );
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(text, stmt_after);
        assert_eq!(length as usize, stmt_after.len());
        let (rc, text, length) = dll_read_wide(
            *get_diag_field_w,
            SQL_HANDLE_STMT,
            stmt,
            1,
            SQL_DIAG_MESSAGE_TEXT,
        );
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(text, stmt_after);
        assert_eq!(length as usize, stmt_after.len() * 2);

        // A fresh DBC sidecar record after the cache uses the three-element
        // prefix on ANSI, wide, and both id-6 forms.
        assert_eq!(
            set_connect_attr(dbc, 9999, std::ptr::dangling_mut::<c_void>(), 0),
            SQL_ERROR
        );
        let dbc_after = format!("{HOST_PREFIX}[{dbms}]invalid attribute/option identifier");
        let (rc, text, length) = rec_ansi(*get_diag_rec, SQL_HANDLE_DBC, dbc);
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(text, dbc_after);
        assert_eq!(length as usize, dbc_after.len());
        let (rc, text, length) = rec_wide(*get_diag_rec_w, SQL_HANDLE_DBC, dbc);
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(text, dbc_after);
        assert_eq!(length as usize, dbc_after.len());
        let (rc, text, length) = dll_read_ansi(
            *get_diag_field,
            SQL_HANDLE_DBC,
            dbc,
            1,
            SQL_DIAG_MESSAGE_TEXT,
        );
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(text, dbc_after);
        assert_eq!(length as usize, dbc_after.len());
        let (rc, text, length) = dll_read_wide(
            *get_diag_field_w,
            SQL_HANDLE_DBC,
            dbc,
            1,
            SQL_DIAG_MESSAGE_TEXT,
        );
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(text, dbc_after);
        assert_eq!(length as usize, dbc_after.len() * 2);

        // A host record on DESC keeps the two-element prefix after the cache.
        assert_eq!(
            get_desc_field(
                desc,
                0,
                9999,
                desc_buffer.as_mut_ptr().cast(),
                desc_buffer.len() as i32,
                &mut desc_length,
            ),
            SQL_ERROR
        );
        let (rc, text, length) = rec_ansi(*get_diag_rec, SQL_HANDLE_DESC, desc);
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(text, desc_host);
        assert_eq!(length as usize, desc_host.len());

        assert_eq!(free(SQL_HANDLE_DESC, desc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }

    env_guard.remove("MOCK_SIDECAR_SQLSTATE");
    env_guard.remove("MOCK_SIDECAR_MESSAGE");
    env_guard.remove("MOCK_SIDECAR_MODE");
}

/// The ANSI `SQLGetDiagRec` message writer truncates on whole characters,
/// returns `SQL_SUCCESS_WITH_INFO`, reports the full composed byte count, and
/// posts no record; null and zero-length destinations succeed and a negative
/// length is `SQL_ERROR`.
#[test]
fn get_diag_rec_message_truncation_keeps_whole_characters() {
    with_mock_env("ok", &[], |library| {
        let handles = alloc_pair(library);
        assert_eq!(
            driver_connect(library, handles.dbc, "DSN=mock"),
            SQL_SUCCESS
        );
        // SAFETY: symbols resolved with the signatures the driver exports.
        let alloc: Symbol<'_, AllocHandleFn> =
            unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
        let free: Symbol<'_, FreeHandleFn> =
            unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
        let set_stmt_attr: Symbol<'_, SetAttrFn> =
            unsafe { library.get(b"SQLSetStmtAttr\0") }.expect("SQLSetStmtAttr");
        let get_diag_rec: Symbol<'_, GetDiagRecFn> =
            unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
        let get_diag_field: Symbol<'_, GetDiagFieldFn> =
            unsafe { library.get(b"SQLGetDiagField\0") }.expect("SQLGetDiagField");

        let mut stmt: SqlHandle = std::ptr::null_mut();
        // SAFETY: the output pointer is writable and the connection is live.
        assert_eq!(
            unsafe { alloc(SQL_HANDLE_STMT, handles.dbc, &mut stmt) },
            SQL_SUCCESS
        );
        // SAFETY: the handle is live.
        assert_eq!(
            unsafe { set_stmt_attr(stmt, SQL_ATTR_ROW_NUMBER, std::ptr::null_mut(), 0) },
            SQL_ERROR
        );

        let expected = host_message(
            "Invalid attribute/option identifier: SQL_ATTR_ROW_NUMBER is a read-only attribute",
        );

        // SAFETY: the buffers are sized and the handle is live.
        unsafe {
            // BufferLength 10 cuts the 25-byte prefix after 9 bytes; the copy
            // is NUL-terminated and the full composed length is reported.
            let mut state = [0u8; 6];
            let mut native_error: i32 = -1;
            let mut truncated = [0xAAu8; 16];
            let mut length: i16 = -1;
            assert_eq!(
                get_diag_rec(
                    SQL_HANDLE_STMT,
                    stmt,
                    1,
                    state.as_mut_ptr(),
                    &mut native_error,
                    truncated.as_mut_ptr(),
                    10,
                    &mut length,
                ),
                SQL_SUCCESS_WITH_INFO
            );
            assert_eq!(state, *b"HY092\0");
            assert_eq!(native_error, 0);
            assert_eq!(&truncated[..9], b"[Flex Con");
            assert_eq!(truncated[9], 0);
            assert_eq!(truncated[10], 0xAA);
            assert_eq!(length as usize, expected.len());

            // No new record was posted.
            let (rc, number) =
                dll_read_i32(*get_diag_field, SQL_HANDLE_STMT, stmt, 0, SQL_DIAG_NUMBER);
            assert_eq!(rc, SQL_SUCCESS);
            assert_eq!(number, 1);
            assert_eq!(
                get_diag_rec(
                    SQL_HANDLE_STMT,
                    stmt,
                    2,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                ),
                SQL_NO_DATA
            );

            // A null destination reports the same full length and succeeds.
            let mut length: i16 = -1;
            assert_eq!(
                get_diag_rec(
                    SQL_HANDLE_STMT,
                    stmt,
                    1,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    64,
                    &mut length,
                ),
                SQL_SUCCESS
            );
            assert_eq!(length as usize, expected.len());

            // BufferLength 0 writes nothing and reports the same length.
            let mut untouched = [0xAAu8; 16];
            let mut length: i16 = -1;
            assert_eq!(
                get_diag_rec(
                    SQL_HANDLE_STMT,
                    stmt,
                    1,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    untouched.as_mut_ptr(),
                    0,
                    &mut length,
                ),
                SQL_SUCCESS
            );
            assert_eq!(untouched, [0xAAu8; 16]);
            assert_eq!(length as usize, expected.len());

            // A negative BufferLength is SQL_ERROR with nothing written.
            let mut untouched = [0xAAu8; 16];
            let mut length: i16 = -7;
            assert_eq!(
                get_diag_rec(
                    SQL_HANDLE_STMT,
                    stmt,
                    1,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    untouched.as_mut_ptr(),
                    -1,
                    &mut length,
                ),
                SQL_ERROR
            );
            assert_eq!(untouched, [0xAAu8; 16]);
            assert_eq!(length, -7);
            let (rc, number) =
                dll_read_i32(*get_diag_field, SQL_HANDLE_STMT, stmt, 0, SQL_DIAG_NUMBER);
            assert_eq!(rc, SQL_SUCCESS);
            assert_eq!(number, 1);

            assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        }
        free_pair(library, &handles);
    });
}

/// Every diagnostic record's `(state, row_number, column_number)` through the
/// DLL, asserting `count` records exist.
fn dll_diag_records(
    get_diag_rec: GetDiagRecFn,
    get_diag_field: GetDiagFieldFn,
    stmt: SqlHandle,
    count: i16,
) -> Vec<(String, isize, i32)> {
    let mut records = Vec::new();
    for record in 1..=count {
        let mut state = [0u8; 6];
        let mut native: i32 = 0;
        let mut message = [0u8; 512];
        let mut length: i16 = 0;
        // SAFETY: the buffers are sized and the handle is live.
        let rc = unsafe {
            get_diag_rec(
                SQL_HANDLE_STMT,
                stmt,
                record,
                state.as_mut_ptr(),
                &mut native,
                message.as_mut_ptr(),
                message.len() as i16,
                &mut length,
            )
        };
        assert!(
            rc == SQL_SUCCESS || rc == SQL_SUCCESS_WITH_INFO,
            "record {record} returned {rc}"
        );
        let sql_state = String::from_utf8_lossy(&state[..5]).into_owned();
        let (row_rc, row_number) = dll_read_isize(
            get_diag_field,
            SQL_HANDLE_STMT,
            stmt,
            record,
            SQL_DIAG_ROW_NUMBER,
        );
        assert_eq!(row_rc, SQL_SUCCESS);
        let (column_rc, column_number) = dll_read_i32(
            get_diag_field,
            SQL_HANDLE_STMT,
            stmt,
            record,
            SQL_DIAG_COLUMN_NUMBER,
        );
        assert_eq!(column_rc, SQL_SUCCESS);
        records.push((sql_state, row_number, column_number));
    }
    records
}

/// `SQLFetchScroll` through the real DLL: a 20-row rowset over `many_rows` with
/// a `SQL_C_TYPE_DATE` binding retains all 20 per-row `07006` records with
/// rowset-element row numbers and no `01S01`.
#[test]
fn diag_fetch_scroll_row_numbers_through_the_dll() {
    with_mock(|library| {
        // SAFETY: symbols resolved with the signatures the driver exports.
        let alloc: Symbol<'_, AllocHandleFn> =
            unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
        let free: Symbol<'_, FreeHandleFn> =
            unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
        let set_attr: Symbol<'_, SetAttrFn> =
            unsafe { library.get(b"SQLSetStmtAttr\0") }.expect("SQLSetStmtAttr");
        let exec_direct: Symbol<'_, ExecDirectFn> =
            unsafe { library.get(b"SQLExecDirect\0") }.expect("SQLExecDirect");
        let bind_col: Symbol<'_, BindColFn> =
            unsafe { library.get(b"SQLBindCol\0") }.expect("SQLBindCol");
        let fetch_scroll: Symbol<'_, FetchScrollFn> =
            unsafe { library.get(b"SQLFetchScroll\0") }.expect("SQLFetchScroll");
        let get_diag_rec: Symbol<'_, GetDiagRecFn> =
            unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
        let get_diag_field: Symbol<'_, GetDiagFieldFn> =
            unsafe { library.get(b"SQLGetDiagField\0") }.expect("SQLGetDiagField");

        let handles = alloc_pair(library);
        assert_eq!(
            driver_connect(library, handles.dbc, "DSN=mock"),
            SQL_SUCCESS
        );
        let mut stmt: SqlHandle = std::ptr::null_mut();
        let mut dates = [0u8; 20 * 6];
        let mut indicators = [0isize; 20];
        let mut statuses = [SQL_ROW_NOROW; 20];
        let mut rows_fetched: usize = 0;

        unsafe {
            assert_eq!(alloc(SQL_HANDLE_STMT, handles.dbc, &mut stmt), SQL_SUCCESS);
            assert_eq!(
                set_attr(stmt, SQL_ATTR_ROW_ARRAY_SIZE, 20usize as *mut c_void, 0),
                SQL_SUCCESS
            );
            assert_eq!(
                set_attr(
                    stmt,
                    SQL_ATTR_ROW_STATUS_PTR,
                    statuses.as_mut_ptr().cast(),
                    0
                ),
                SQL_SUCCESS
            );
            assert_eq!(
                set_attr(
                    stmt,
                    SQL_ATTR_ROWS_FETCHED_PTR,
                    (&mut rows_fetched as *mut usize).cast(),
                    0
                ),
                SQL_SUCCESS
            );
            assert_eq!(
                bind_col(
                    stmt,
                    1,
                    SQL_C_TYPE_DATE,
                    dates.as_mut_ptr().cast(),
                    0,
                    indicators.as_mut_ptr(),
                ),
                SQL_SUCCESS
            );
            let mut query = b"select n from many_rows\0".to_vec();
            assert_eq!(exec_direct(stmt, query.as_mut_ptr(), -3), SQL_SUCCESS);
            assert_eq!(fetch_scroll(stmt, SQL_FETCH_NEXT, 0), SQL_ERROR);
        }

        assert_eq!(rows_fetched, 20);
        assert_eq!(statuses, [SQL_ROW_ERROR; 20]);
        let (rc, number) = dll_read_i32(*get_diag_field, SQL_HANDLE_STMT, stmt, 0, SQL_DIAG_NUMBER);
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(number, 20);

        let records = dll_diag_records(*get_diag_rec, *get_diag_field, stmt, 20);
        for (index, (state, row_number, column_number)) in records.iter().enumerate() {
            assert_eq!(state, "07006", "record {}", index + 1);
            assert_eq!(*row_number, index as isize + 1);
            assert_eq!(*column_number, -1);
        }

        let mut state = [0u8; 6];
        let mut native: i32 = 0;
        let mut message = [0u8; 64];
        let mut length: i16 = 0;
        let rc = unsafe {
            get_diag_rec(
                SQL_HANDLE_STMT,
                stmt,
                21,
                state.as_mut_ptr(),
                &mut native,
                message.as_mut_ptr(),
                message.len() as i16,
                &mut length,
            )
        };
        assert_eq!(rc, SQL_NO_DATA, "record 21 is past the end");
        assert_eq!(unsafe { free(SQL_HANDLE_STMT, stmt) }, SQL_SUCCESS);
        free_pair(library, &handles);
    });
}

/// `SQLExtendedFetch` through the real DLL: a 20-row rowset over `many_rows`
/// with a `SQL_C_TYPE_DATE` binding retains all 40 records grouped per row as
/// `[07006, 01S01]` with row numbers 1,1..20,20.
#[test]
fn diag_extended_fetch_row_numbers_through_the_dll() {
    with_mock(|library| {
        // SAFETY: symbols resolved with the signatures the driver exports.
        let alloc: Symbol<'_, AllocHandleFn> =
            unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
        let free: Symbol<'_, FreeHandleFn> =
            unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
        let set_attr: Symbol<'_, SetAttrFn> =
            unsafe { library.get(b"SQLSetStmtAttr\0") }.expect("SQLSetStmtAttr");
        let exec_direct: Symbol<'_, ExecDirectFn> =
            unsafe { library.get(b"SQLExecDirect\0") }.expect("SQLExecDirect");
        let bind_col: Symbol<'_, BindColFn> =
            unsafe { library.get(b"SQLBindCol\0") }.expect("SQLBindCol");
        let extended_fetch: Symbol<'_, ExtendedFetchFn> =
            unsafe { library.get(b"SQLExtendedFetch\0") }.expect("SQLExtendedFetch");
        let get_diag_rec: Symbol<'_, GetDiagRecFn> =
            unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
        let get_diag_field: Symbol<'_, GetDiagFieldFn> =
            unsafe { library.get(b"SQLGetDiagField\0") }.expect("SQLGetDiagField");

        let handles = alloc_pair(library);
        assert_eq!(
            driver_connect(library, handles.dbc, "DSN=mock"),
            SQL_SUCCESS
        );
        let mut stmt: SqlHandle = std::ptr::null_mut();
        let mut dates = [0u8; 20 * 6];
        let mut indicators = [0isize; 20];
        let mut statuses = [SQL_ROW_NOROW; 20];
        let mut row_count: usize = 0;

        let fetch_return = unsafe {
            assert_eq!(alloc(SQL_HANDLE_STMT, handles.dbc, &mut stmt), SQL_SUCCESS);
            assert_eq!(
                set_attr(stmt, SQL_ATTR_ROW_ARRAY_SIZE, 20usize as *mut c_void, 0),
                SQL_SUCCESS
            );
            assert_eq!(
                bind_col(
                    stmt,
                    1,
                    SQL_C_TYPE_DATE,
                    dates.as_mut_ptr().cast(),
                    0,
                    indicators.as_mut_ptr(),
                ),
                SQL_SUCCESS
            );
            let mut query = b"select n from many_rows\0".to_vec();
            assert_eq!(exec_direct(stmt, query.as_mut_ptr(), -3), SQL_SUCCESS);
            extended_fetch(
                stmt,
                SQL_FETCH_NEXT as u16,
                0,
                &mut row_count,
                statuses.as_mut_ptr(),
            )
        };
        assert_eq!(fetch_return, SQL_SUCCESS_WITH_INFO);
        assert_eq!(row_count, 20);
        assert_eq!(statuses, [SQL_ROW_ERROR; 20]);
        let (rc, number) = dll_read_i32(*get_diag_field, SQL_HANDLE_STMT, stmt, 0, SQL_DIAG_NUMBER);
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(number, 40);

        let records = dll_diag_records(*get_diag_rec, *get_diag_field, stmt, 40);
        for (index, (state, row_number, column_number)) in records.iter().enumerate() {
            let expected_row = index as isize / 2 + 1;
            let expected_state = if index % 2 == 0 { "07006" } else { "01S01" };
            assert_eq!(state, expected_state, "record {}", index + 1);
            assert_eq!(*row_number, expected_row, "record {}", index + 1);
            assert_eq!(*column_number, -1, "record {}", index + 1);
        }

        let mut state = [0u8; 6];
        let mut native: i32 = 0;
        let mut message = [0u8; 64];
        let mut length: i16 = 0;
        let rc = unsafe {
            get_diag_rec(
                SQL_HANDLE_STMT,
                stmt,
                41,
                state.as_mut_ptr(),
                &mut native,
                message.as_mut_ptr(),
                message.len() as i16,
                &mut length,
            )
        };
        assert_eq!(rc, SQL_NO_DATA, "record 41 is past the end");
        assert_eq!(unsafe { free(SQL_HANDLE_STMT, stmt) }, SQL_SUCCESS);
        free_pair(library, &handles);
    });
}
