#![allow(non_snake_case)]
// ABI test binaries are test-only; clippy's test allowances do not cover
// helper functions outside `#[test]`, and the DLL calls are raw C ABI.
#![allow(clippy::expect_used, clippy::panic, clippy::undocumented_unsafe_blocks)]
#![allow(clippy::too_many_lines)]

mod common;

use common::*;
use flex_odbc::odbc::SQLULEN;
use flex_odbc::platform::{decode_ansi, encode_ansi};

/// The `SQL_FUNC_EXISTS` macro over a 250-word ODBC3 bitmap.
#[test]
fn attributes_through_the_dll() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let _config = DriverConfigFixture::with_sidecar(mock.as_path());
    let temp = tempfile::tempdir().expect("tempdir");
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
    let prepare: Symbol<'_, PrepareFn> =
        unsafe { library.get(b"SQLPrepare\0") }.expect("SQLPrepare");
    let close_cursor: Symbol<'_, CloseCursorFn> =
        unsafe { library.get(b"SQLCloseCursor\0") }.expect("SQLCloseCursor");
    let free_stmt: Symbol<'_, FreeStmtFn> =
        unsafe { library.get(b"SQLFreeStmt\0") }.expect("SQLFreeStmt");
    let fetch: Symbol<'_, FetchFn> = unsafe { library.get(b"SQLFetch\0") }.expect("SQLFetch");
    let get_data: Symbol<'_, GetDataFn> =
        unsafe { library.get(b"SQLGetData\0") }.expect("SQLGetData");
    let bind_col: Symbol<'_, BindColFn> =
        unsafe { library.get(b"SQLBindCol\0") }.expect("SQLBindCol");
    let get_info: Symbol<'_, GetInfoFn> =
        unsafe { library.get(b"SQLGetInfo\0") }.expect("SQLGetInfo");
    let set_stmt_attr: Symbol<'_, SetAttrFn> =
        unsafe { library.get(b"SQLSetStmtAttr\0") }.expect("SQLSetStmtAttr");
    let get_stmt_attr: Symbol<'_, GetAttrFn> =
        unsafe { library.get(b"SQLGetStmtAttr\0") }.expect("SQLGetStmtAttr");
    let set_connect_attr: Symbol<'_, SetAttrFn> =
        unsafe { library.get(b"SQLSetConnectAttr\0") }.expect("SQLSetConnectAttr");
    let get_connect_attr: Symbol<'_, GetAttrFn> =
        unsafe { library.get(b"SQLGetConnectAttr\0") }.expect("SQLGetConnectAttr");

    let attribute_frames = |line: &str| -> usize {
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

        macro_rules! expect_row_number_24000 {
            ($context:expr) => {{
                let mut row_number: usize = 0;
                assert_eq!(
                    get_stmt_attr(
                        stmt,
                        SQL_ATTR_ROW_NUMBER,
                        std::ptr::addr_of_mut!(row_number).cast(),
                        std::mem::size_of::<usize>() as i32,
                        &mut length,
                    ),
                    SQL_ERROR,
                    $context
                );
                assert_eq!(
                    diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
                    *b"24000",
                    $context
                );
            }};
        }
        macro_rules! assert_row_number {
            ($expected:expr, $context:expr) => {{
                let mut row_number: usize = 0;
                assert_eq!(
                    get_stmt_attr(
                        stmt,
                        SQL_ATTR_ROW_NUMBER,
                        std::ptr::addr_of_mut!(row_number).cast(),
                        std::mem::size_of::<usize>() as i32,
                        &mut length,
                    ),
                    SQL_SUCCESS,
                    $context
                );
                assert_eq!(row_number, $expected, $context);
            }};
        }

        // SQL_ATTR_MAX_ROWS limits how many rows the cursor returns.
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);
        // A statement with no cursor: SQL_ATTR_ROW_NUMBER is 24000.
        expect_row_number_24000!("row number before any query");
        let mut max_rows: usize = 99;
        assert_eq!(
            get_stmt_attr(
                stmt,
                SQL_ATTR_MAX_ROWS,
                std::ptr::addr_of_mut!(max_rows).cast(),
                std::mem::size_of::<usize>() as i32,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(max_rows, 0);
        // ValuePtr carries the integer by value for an integer attribute.
        assert_eq!(
            set_stmt_attr(stmt, SQL_ATTR_MAX_ROWS, 2usize as *mut c_void, 0),
            SQL_SUCCESS
        );

        // A prepared statement opens no cursor.
        let mut prepared_text =
            b"select customer_id from customers order by customer_id\0".to_vec();
        assert_eq!(prepare(stmt, prepared_text.as_mut_ptr(), -3), SQL_SUCCESS);
        expect_row_number_24000!("row number after prepare");

        let mut text = b"select customer_id from customers order by customer_id\0".to_vec();
        assert_eq!(exec_direct(stmt, text.as_mut_ptr(), -3), SQL_SUCCESS);
        // The cursor is before the first row until SQLFetch returns one.
        expect_row_number_24000!("row number before the first fetch");
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_row_number!(1, "row number on the first row");
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_row_number!(2, "row number on the second row");
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        expect_row_number_24000!("row number past the end");
        // A repeated fetch stays SQL_NO_DATA and the get stays 24000.
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        expect_row_number_24000!("row number stays past the end");

        // SQLCloseCursor and SQLFreeStmt(SQL_CLOSE) both remove the cursor.
        assert_eq!(exec_direct(stmt, text.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        expect_row_number_24000!("row number after SQLCloseCursor");
        assert_eq!(exec_direct(stmt, text.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(free_stmt(stmt, SQL_CLOSE), SQL_SUCCESS);
        expect_row_number_24000!("row number after SQLFreeStmt(SQL_CLOSE)");

        // A non-query execute installs no result set.
        let mut non_query =
            b"create table row_count_temp (id int not null, name varchar(20) null)\0".to_vec();
        assert_eq!(exec_direct(stmt, non_query.as_mut_ptr(), -3), SQL_SUCCESS);
        expect_row_number_24000!("row number after a non-query execute");

        // The row number is read-only.
        assert_eq!(
            set_stmt_attr(stmt, SQL_ATTR_ROW_NUMBER, 2usize as *mut c_void, 0),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY092"
        );
        // A negative MAX_ROWS is an illegal value, not an unimplemented one.
        assert_eq!(
            set_stmt_attr(stmt, SQL_ATTR_MAX_ROWS, (-1isize) as *mut c_void, 0),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY024"
        );

        // SQL_ATTR_QUERY_TIMEOUT is SQLULEN, stores every nonnegative value,
        // and reads it back without a 01S02 substitution; 0 means no deadline.
        let mut query_timeout: usize = usize::MAX;
        assert_eq!(
            set_stmt_attr(stmt, SQL_ATTR_QUERY_TIMEOUT, 5usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(
            get_stmt_attr(
                stmt,
                SQL_ATTR_QUERY_TIMEOUT,
                std::ptr::addr_of_mut!(query_timeout).cast(),
                std::mem::size_of::<usize>() as i32,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(query_timeout, 5, "a positive query timeout is read back");
        assert_eq!(
            set_stmt_attr(stmt, SQL_ATTR_QUERY_TIMEOUT, std::ptr::null_mut(), 0),
            SQL_SUCCESS
        );
        assert_eq!(
            get_stmt_attr(
                stmt,
                SQL_ATTR_QUERY_TIMEOUT,
                std::ptr::addr_of_mut!(query_timeout).cast(),
                std::mem::size_of::<usize>() as i32,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(query_timeout, 0, "0 is stored and reads back");

        // SQL_ASYNC_MODE is host-owned, 4 bytes, and sends no get_info frame.
        let info_before = attribute_frames("request get_info");
        let mut async_mode: u32 = u32::MAX;
        let mut info_length: i16 = -1;
        assert_eq!(
            get_info(
                dbc,
                SQL_ASYNC_MODE,
                std::ptr::addr_of_mut!(async_mode).cast(),
                4,
                &mut info_length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(async_mode, SQL_AM_STATEMENT);
        assert_eq!(info_length, 4);
        assert_eq!(attribute_frames("request get_info"), info_before);

        // SQL_ATTR_ASYNC_ENABLE is host-owned at statement and connection
        // scope: 4-byte OFF/ON round-trip, HY024 on other values, effective
        // connection inheritance/override, and no attribute frames.
        let set_before = attribute_frames("request set_attribute");
        let get_before = attribute_frames("request get_attribute");
        let mut async_enable: u32 = u32::MAX;
        assert_eq!(
            get_stmt_attr(
                stmt,
                SQL_ATTR_ASYNC_ENABLE,
                std::ptr::addr_of_mut!(async_enable).cast(),
                4,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(async_enable, SQL_ASYNC_ENABLE_OFF as u32);
        assert_eq!(
            set_connect_attr(
                dbc,
                SQL_ATTR_ASYNC_ENABLE,
                SQL_ASYNC_ENABLE_ON as *mut c_void,
                0,
            ),
            SQL_SUCCESS
        );
        async_enable = 0;
        assert_eq!(
            get_stmt_attr(
                stmt,
                SQL_ATTR_ASYNC_ENABLE,
                std::ptr::addr_of_mut!(async_enable).cast(),
                4,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            async_enable, SQL_ASYNC_ENABLE_ON as u32,
            "a statement without an override inherits the connection value"
        );
        assert_eq!(
            set_stmt_attr(
                stmt,
                SQL_ATTR_ASYNC_ENABLE,
                SQL_ASYNC_ENABLE_OFF as *mut c_void,
                0,
            ),
            SQL_SUCCESS
        );
        async_enable = u32::MAX;
        assert_eq!(
            get_stmt_attr(
                stmt,
                SQL_ATTR_ASYNC_ENABLE,
                std::ptr::addr_of_mut!(async_enable).cast(),
                4,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(async_enable, SQL_ASYNC_ENABLE_OFF as u32);
        assert_eq!(
            set_connect_attr(
                dbc,
                SQL_ATTR_ASYNC_ENABLE,
                SQL_ASYNC_ENABLE_OFF as *mut c_void,
                0,
            ),
            SQL_SUCCESS
        );
        for invalid in [2usize, usize::MAX] {
            assert_eq!(
                set_stmt_attr(stmt, SQL_ATTR_ASYNC_ENABLE, invalid as *mut c_void, 0),
                SQL_ERROR
            );
            assert_eq!(
                diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
                *b"HY024"
            );
        }
        assert_eq!(attribute_frames("request set_attribute"), set_before);
        assert_eq!(attribute_frames("request get_attribute"), get_before);

        // SQL_ATTR_MAX_LENGTH is host-owned, reads back at SQLULEN width, and
        // applies to the first SQLGetData and to bound fetches.
        let mut max_length: u64 = u64::MAX;
        assert_eq!(
            get_stmt_attr(
                stmt,
                SQL_ATTR_MAX_LENGTH,
                std::ptr::addr_of_mut!(max_length).cast(),
                std::mem::size_of::<u64>() as i32,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(max_length, 0);
        let set_before = attribute_frames("request set_attribute");
        let get_before = attribute_frames("request get_attribute");
        assert_eq!(
            set_stmt_attr(
                stmt,
                SQL_ATTR_MAX_LENGTH,
                5_000_000_000usize as *mut c_void,
                0,
            ),
            SQL_SUCCESS
        );
        let mut max_length_width = [0xAAu8; 8];
        assert_eq!(
            get_stmt_attr(
                stmt,
                SQL_ATTR_MAX_LENGTH,
                max_length_width.as_mut_ptr().cast(),
                std::mem::size_of::<SQLULEN>() as i32,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(u64::from_ne_bytes(max_length_width), 5_000_000_000);
        assert_eq!(attribute_frames("request set_attribute"), set_before);
        assert_eq!(attribute_frames("request get_attribute"), get_before);
        assert_eq!(
            set_connect_attr(dbc, SQL_ATTR_MAX_LENGTH, 3usize as *mut c_void, 0),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"HY092"
        );
        assert_eq!(
            get_connect_attr(
                dbc,
                SQL_ATTR_MAX_LENGTH,
                std::ptr::addr_of_mut!(async_enable).cast(),
                4,
                &mut length,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"HY092"
        );
        assert_eq!(
            set_stmt_attr(stmt, SQL_ATTR_MAX_LENGTH, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        let mut name_query = b"select name from customers order by customer_id\0".to_vec();
        assert_eq!(exec_direct(stmt, name_query.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        let mut data = [0xAAu8; 16];
        let mut indicator: isize = 0;
        assert_eq!(
            get_data(
                stmt,
                1,
                SQL_C_CHAR,
                data.as_mut_ptr().cast(),
                data.len() as isize,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!(indicator, 3);
        assert_eq!(&data[..4], b"Ali\0");
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        let mut bound = [0xAAu8; 16];
        let mut bound_indicator: isize = 0;
        assert_eq!(
            bind_col(
                stmt,
                1,
                SQL_C_CHAR,
                bound.as_mut_ptr().cast(),
                bound.len() as isize,
                &mut bound_indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!(exec_direct(stmt, name_query.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(bound_indicator, 3);
        assert_eq!(&bound[..4], b"Ali\0");
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(free_stmt(stmt, SQL_UNBIND), SQL_SUCCESS);
        assert_eq!(
            set_stmt_attr(stmt, SQL_ATTR_MAX_LENGTH, std::ptr::null_mut(), 0),
            SQL_SUCCESS
        );

        // The forwarded attributes round-trip through the sidecar policy
        // (ADR 0012 decision 3).
        let mut noscan: u32 = u32::MAX;
        assert_eq!(
            set_stmt_attr(stmt, SQL_ATTR_NOSCAN, SQL_NOSCAN_ON as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(
            get_stmt_attr(
                stmt,
                SQL_ATTR_NOSCAN,
                std::ptr::addr_of_mut!(noscan).cast(),
                4,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(noscan, SQL_NOSCAN_ON as u32);
        // Bookmarks on is capability-gated by the host (ADR 0010 decision 12):
        // 1 (SQL_UB_ON, the ODBC 2.x SQL_UB_FIXED alias) and 2
        // (SQL_UB_VARIABLE) are stored and read back.
        let mut bookmarks: SQLULEN = 0;
        assert_eq!(
            set_stmt_attr(stmt, SQL_ATTR_USE_BOOKMARKS, SQL_UB_ON as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(
            get_stmt_attr(
                stmt,
                SQL_ATTR_USE_BOOKMARKS,
                std::ptr::addr_of_mut!(bookmarks).cast(),
                std::mem::size_of::<SQLULEN>() as i32,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(bookmarks, 1);
        assert_eq!(
            set_stmt_attr(stmt, SQL_ATTR_USE_BOOKMARKS, 2usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(
            get_stmt_attr(
                stmt,
                SQL_ATTR_USE_BOOKMARKS,
                std::ptr::addr_of_mut!(bookmarks).cast(),
                std::mem::size_of::<SQLULEN>() as i32,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(bookmarks, 2);
        // An undefined bookmarks value is an illegal value.
        assert_eq!(
            set_stmt_attr(stmt, SQL_ATTR_USE_BOOKMARKS, 99usize as *mut c_void, 0),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY024"
        );
        // A positive keyset size warns 01S02 and reads back the substituted 0.
        assert_eq!(
            set_stmt_attr(stmt, SQL_ATTR_KEYSET_SIZE, 3usize as *mut c_void, 0),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"01S02"
        );
        let mut keyset_size: usize = usize::MAX;
        assert_eq!(
            get_stmt_attr(
                stmt,
                SQL_ATTR_KEYSET_SIZE,
                std::ptr::addr_of_mut!(keyset_size).cast(),
                std::mem::size_of::<usize>() as i32,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(keyset_size, 0);

        // --- SQL_ATTR_MAX_ROWS requested/effective lifetime ---
        // A set with no cursor open is applied and reads back the request.
        assert_eq!(
            set_stmt_attr(stmt, SQL_ATTR_MAX_ROWS, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(
            get_stmt_attr(
                stmt,
                SQL_ATTR_MAX_ROWS,
                std::ptr::addr_of_mut!(max_rows).cast(),
                std::mem::size_of::<usize>() as i32,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(max_rows, 3);
        let mut row_text = b"select customer_id from customers order by customer_id\0".to_vec();
        assert_eq!(exec_direct(stmt, row_text.as_mut_ptr(), -3), SQL_SUCCESS);
        // The open cursor keeps the effective limit 3; a set to 5 substitutes.
        assert_eq!(
            set_stmt_attr(stmt, SQL_ATTR_MAX_ROWS, 5usize as *mut c_void, 0),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"01S02"
        );
        assert_eq!(
            get_stmt_attr(
                stmt,
                SQL_ATTR_MAX_ROWS,
                std::ptr::addr_of_mut!(max_rows).cast(),
                std::mem::size_of::<usize>() as i32,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(max_rows, 3);
        // SQLCloseCursor restores the requested 5, and the re-execute installs
        // and reports it (five of the six rows).
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(
            get_stmt_attr(
                stmt,
                SQL_ATTR_MAX_ROWS,
                std::ptr::addr_of_mut!(max_rows).cast(),
                std::mem::size_of::<usize>() as i32,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(max_rows, 5);
        assert_eq!(exec_direct(stmt, row_text.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            get_stmt_attr(
                stmt,
                SQL_ATTR_MAX_ROWS,
                std::ptr::addr_of_mut!(max_rows).cast(),
                std::mem::size_of::<usize>() as i32,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(max_rows, 5);
        for row in 1..=5 {
            assert_eq!(fetch(stmt), SQL_SUCCESS, "capped fetch {row}");
        }
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        // SQLFreeStmt(SQL_CLOSE) takes the same restore path.
        assert_eq!(
            set_stmt_attr(stmt, SQL_ATTR_MAX_ROWS, 9usize as *mut c_void, 0),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"01S02"
        );
        assert_eq!(
            get_stmt_attr(
                stmt,
                SQL_ATTR_MAX_ROWS,
                std::ptr::addr_of_mut!(max_rows).cast(),
                std::mem::size_of::<usize>() as i32,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(max_rows, 5);
        assert_eq!(free_stmt(stmt, SQL_CLOSE), SQL_SUCCESS);
        assert_eq!(
            get_stmt_attr(
                stmt,
                SQL_ATTR_MAX_ROWS,
                std::ptr::addr_of_mut!(max_rows).cast(),
                std::mem::size_of::<usize>() as i32,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(max_rows, 9);

        // A replacement execute (a second SQLExecDirect while the cursor is
        // open) behaves as a cursor close followed by a new open: the requested
        // row limit is reinstated for the new cursor rather than the closed
        // cursor's effective limit.
        assert_eq!(
            set_stmt_attr(stmt, SQL_ATTR_MAX_ROWS, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(exec_direct(stmt, row_text.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            set_stmt_attr(stmt, SQL_ATTR_MAX_ROWS, 5usize as *mut c_void, 0),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"01S02"
        );
        assert_eq!(
            get_stmt_attr(
                stmt,
                SQL_ATTR_MAX_ROWS,
                std::ptr::addr_of_mut!(max_rows).cast(),
                std::mem::size_of::<usize>() as i32,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(max_rows, 3);
        // A positive keyset request made while the cursor is open keeps the
        // substitute 0 for that cursor.
        assert_eq!(
            set_stmt_attr(stmt, SQL_ATTR_KEYSET_SIZE, 7usize as *mut c_void, 0),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"01S02"
        );
        assert_eq!(
            get_stmt_attr(
                stmt,
                SQL_ATTR_KEYSET_SIZE,
                std::ptr::addr_of_mut!(keyset_size).cast(),
                std::mem::size_of::<usize>() as i32,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(keyset_size, 0);
        // The replacement execute installs the requested 5 and caps at 5, and
        // re-applies the keyset substitute.
        assert_eq!(exec_direct(stmt, row_text.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            get_stmt_attr(
                stmt,
                SQL_ATTR_MAX_ROWS,
                std::ptr::addr_of_mut!(max_rows).cast(),
                std::mem::size_of::<usize>() as i32,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(max_rows, 5);
        assert_eq!(
            get_stmt_attr(
                stmt,
                SQL_ATTR_KEYSET_SIZE,
                std::ptr::addr_of_mut!(keyset_size).cast(),
                std::mem::size_of::<usize>() as i32,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(keyset_size, 0);
        for row in 1..=5 {
            assert_eq!(fetch(stmt), SQL_SUCCESS, "replacement fetch {row}");
        }
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        // Reset the keyset request and close the replacement cursor so the
        // keyset section below starts from the same state as before.
        assert_eq!(
            set_stmt_attr(stmt, SQL_ATTR_KEYSET_SIZE, 3usize as *mut c_void, 0),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(
            set_stmt_attr(stmt, SQL_ATTR_MAX_ROWS, 9usize as *mut c_void, 0),
            SQL_SUCCESS
        );

        // --- SQL_ATTR_KEYSET_SIZE requested/effective lifetime ---
        // The closes above restored the requested 3; opening a cursor
        // re-applies the substituted 0. Neither host-owned attribute sends an
        // attribute frame.
        let attribute_sets_before = attribute_frames("request set_attribute");
        let attribute_gets_before = attribute_frames("request get_attribute");
        assert_eq!(
            get_stmt_attr(
                stmt,
                SQL_ATTR_KEYSET_SIZE,
                std::ptr::addr_of_mut!(keyset_size).cast(),
                std::mem::size_of::<usize>() as i32,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(keyset_size, 3);
        assert_eq!(exec_direct(stmt, row_text.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            get_stmt_attr(
                stmt,
                SQL_ATTR_KEYSET_SIZE,
                std::ptr::addr_of_mut!(keyset_size).cast(),
                std::mem::size_of::<usize>() as i32,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(keyset_size, 0);
        // The close restores the requested 3; the next execute re-applies 0.
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(
            get_stmt_attr(
                stmt,
                SQL_ATTR_KEYSET_SIZE,
                std::ptr::addr_of_mut!(keyset_size).cast(),
                std::mem::size_of::<usize>() as i32,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(keyset_size, 3);
        assert_eq!(exec_direct(stmt, row_text.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            get_stmt_attr(
                stmt,
                SQL_ATTR_KEYSET_SIZE,
                std::ptr::addr_of_mut!(keyset_size).cast(),
                std::mem::size_of::<usize>() as i32,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(keyset_size, 0);
        // A negative value is HY024 and leaves the effective value unchanged.
        assert_eq!(
            set_stmt_attr(stmt, SQL_ATTR_KEYSET_SIZE, (-1isize) as *mut c_void, 0),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY024"
        );
        assert_eq!(
            get_stmt_attr(
                stmt,
                SQL_ATTR_KEYSET_SIZE,
                std::ptr::addr_of_mut!(keyset_size).cast(),
                std::mem::size_of::<usize>() as i32,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(keyset_size, 0);
        // SQLFreeStmt(SQL_CLOSE) restores the request too.
        assert_eq!(free_stmt(stmt, SQL_CLOSE), SQL_SUCCESS);
        assert_eq!(
            get_stmt_attr(
                stmt,
                SQL_ATTR_KEYSET_SIZE,
                std::ptr::addr_of_mut!(keyset_size).cast(),
                std::mem::size_of::<usize>() as i32,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(keyset_size, 3);
        assert_eq!(
            attribute_frames("request set_attribute"),
            attribute_sets_before
        );
        assert_eq!(
            attribute_frames("request get_attribute"),
            attribute_gets_before
        );
        // SQL_ATTR_METADATA_ID is forwarded at both scopes: default 0, 0/1
        // round-trip, HY024 on invalid values, a 4-byte output width, and
        // statement inheritance/override against the connection value.
        let mut metadata: u32 = u32::MAX;
        assert_eq!(
            get_stmt_attr(
                stmt,
                SQL_ATTR_METADATA_ID,
                std::ptr::addr_of_mut!(metadata).cast(),
                4,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(metadata, 0);
        let set_before = attribute_frames("request set_attribute");
        let get_before = attribute_frames("request get_attribute");
        assert_eq!(
            set_stmt_attr(
                stmt,
                SQL_ATTR_METADATA_ID,
                SQL_METADATA_ID_ON as *mut c_void,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(attribute_frames("request set_attribute"), set_before + 1);
        let mut metadata_width = [0xAAu8; 8];
        assert_eq!(
            get_stmt_attr(
                stmt,
                SQL_ATTR_METADATA_ID,
                metadata_width.as_mut_ptr().cast(),
                8,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(attribute_frames("request get_attribute"), get_before + 1);
        assert_eq!(&metadata_width[..4], &1u32.to_le_bytes());
        assert!(metadata_width[4..].iter().all(|byte| *byte == 0xAA));
        for invalid in [2usize, usize::MAX] {
            assert_eq!(
                set_stmt_attr(stmt, SQL_ATTR_METADATA_ID, invalid as *mut c_void, 0,),
                SQL_ERROR
            );
            assert_eq!(
                diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
                *b"HY024"
            );
            metadata = 0;
            assert_eq!(
                get_stmt_attr(
                    stmt,
                    SQL_ATTR_METADATA_ID,
                    std::ptr::addr_of_mut!(metadata).cast(),
                    4,
                    &mut length,
                ),
                SQL_SUCCESS
            );
            assert_eq!(metadata, 1, "a rejected value leaves the stored one");
        }

        let mut connection_metadata: u32 = u32::MAX;
        assert_eq!(
            get_connect_attr(
                dbc,
                SQL_ATTR_METADATA_ID,
                std::ptr::addr_of_mut!(connection_metadata).cast(),
                4,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(connection_metadata, 0);
        let set_before = attribute_frames("request set_attribute");
        assert_eq!(
            set_connect_attr(
                dbc,
                SQL_ATTR_METADATA_ID,
                SQL_METADATA_ID_ON as *mut c_void,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(attribute_frames("request set_attribute"), set_before + 1);
        let mut connection_width = [0xAAu8; 8];
        assert_eq!(
            get_connect_attr(
                dbc,
                SQL_ATTR_METADATA_ID,
                connection_width.as_mut_ptr().cast(),
                8,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(&connection_width[..4], &1u32.to_le_bytes());
        assert!(connection_width[4..].iter().all(|byte| *byte == 0xAA));
        assert_eq!(
            set_connect_attr(dbc, SQL_ATTR_METADATA_ID, 2usize as *mut c_void, 0),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"HY024"
        );
        connection_metadata = 0;
        assert_eq!(
            get_connect_attr(
                dbc,
                SQL_ATTR_METADATA_ID,
                std::ptr::addr_of_mut!(connection_metadata).cast(),
                4,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(connection_metadata, 1);
        // A statement-level override survives a later connection change.
        assert_eq!(
            set_connect_attr(dbc, SQL_ATTR_METADATA_ID, std::ptr::null_mut(), 0),
            SQL_SUCCESS
        );
        metadata = 0;
        assert_eq!(
            get_stmt_attr(
                stmt,
                SQL_ATTR_METADATA_ID,
                std::ptr::addr_of_mut!(metadata).cast(),
                4,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(metadata, 1);
        // A statement without an override inherits and tracks the connection.
        let mut second: SqlHandle = std::ptr::null_mut();
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut second), SQL_SUCCESS);
        metadata = u32::MAX;
        assert_eq!(
            get_stmt_attr(
                second,
                SQL_ATTR_METADATA_ID,
                std::ptr::addr_of_mut!(metadata).cast(),
                4,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(metadata, 0);
        assert_eq!(
            set_connect_attr(
                dbc,
                SQL_ATTR_METADATA_ID,
                SQL_METADATA_ID_ON as *mut c_void,
                0,
            ),
            SQL_SUCCESS
        );
        metadata = 0;
        assert_eq!(
            get_stmt_attr(
                second,
                SQL_ATTR_METADATA_ID,
                std::ptr::addr_of_mut!(metadata).cast(),
                4,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(metadata, 1);
        assert_eq!(free(SQL_HANDLE_STMT, second), SQL_SUCCESS);
        // An unknown identifier is HY092.
        assert_eq!(
            set_stmt_attr(stmt, 0x7FFF, std::ptr::null_mut(), 0),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY092"
        );

        // SQL_ATTR_CONCURRENCY: the default reads back read-only, every
        // updatable concurrency is a temporary 01S02 substitute that reads
        // back read-only, and read-only is accepted with no diagnostic.
        let mut concurrency: u32 = u32::MAX;
        assert_eq!(
            get_stmt_attr(
                stmt,
                SQL_ATTR_CONCURRENCY,
                std::ptr::addr_of_mut!(concurrency).cast(),
                4,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(concurrency, SQL_CONCUR_READ_ONLY as u32);
        for requested in [SQL_CONCUR_VALUES, SQL_CONCUR_ROWVER, SQL_CONCUR_LOCK] {
            assert_eq!(
                set_stmt_attr(stmt, SQL_ATTR_CONCURRENCY, requested as *mut c_void, 0,),
                SQL_SUCCESS_WITH_INFO
            );
            assert_eq!(
                diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
                *b"01S02"
            );
            assert_eq!(
                get_stmt_attr(
                    stmt,
                    SQL_ATTR_CONCURRENCY,
                    std::ptr::addr_of_mut!(concurrency).cast(),
                    4,
                    &mut length,
                ),
                SQL_SUCCESS
            );
            assert_eq!(concurrency, SQL_CONCUR_READ_ONLY as u32);
        }
        assert_eq!(
            set_stmt_attr(
                stmt,
                SQL_ATTR_CONCURRENCY,
                SQL_CONCUR_READ_ONLY as *mut c_void,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            diagnostic_return(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            SQL_NO_DATA
        );
        assert_eq!(
            get_stmt_attr(
                stmt,
                SQL_ATTR_CONCURRENCY,
                std::ptr::addr_of_mut!(concurrency).cast(),
                4,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(concurrency, SQL_CONCUR_READ_ONLY as u32);

        // SQLCloseCursor restores the requested concurrency after a
        // substituted set and an execute.
        assert_eq!(
            set_stmt_attr(
                stmt,
                SQL_ATTR_CONCURRENCY,
                SQL_CONCUR_ROWVER as *mut c_void,
                0
            ),
            SQL_SUCCESS_WITH_INFO
        );
        let mut concurrency_text =
            b"select customer_id from customers order by customer_id\0".to_vec();
        assert_eq!(
            exec_direct(stmt, concurrency_text.as_mut_ptr(), -3),
            SQL_SUCCESS
        );
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(
            get_stmt_attr(
                stmt,
                SQL_ATTR_CONCURRENCY,
                std::ptr::addr_of_mut!(concurrency).cast(),
                4,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(concurrency, SQL_CONCUR_ROWVER as u32);
        // Opening the next cursor re-applies the substitute for its lifetime.
        assert_eq!(
            exec_direct(stmt, concurrency_text.as_mut_ptr(), -3),
            SQL_SUCCESS
        );
        assert_eq!(
            get_stmt_attr(
                stmt,
                SQL_ATTR_CONCURRENCY,
                std::ptr::addr_of_mut!(concurrency).cast(),
                4,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(concurrency, SQL_CONCUR_READ_ONLY as u32);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(
            get_stmt_attr(
                stmt,
                SQL_ATTR_CONCURRENCY,
                std::ptr::addr_of_mut!(concurrency).cast(),
                4,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(concurrency, SQL_CONCUR_ROWVER as u32);

        // SQLFreeStmt(SQL_CLOSE) restores it too.
        assert_eq!(
            set_stmt_attr(
                stmt,
                SQL_ATTR_CONCURRENCY,
                SQL_CONCUR_LOCK as *mut c_void,
                0
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(
            exec_direct(stmt, concurrency_text.as_mut_ptr(), -3),
            SQL_SUCCESS
        );
        assert_eq!(free_stmt(stmt, SQL_CLOSE), SQL_SUCCESS);
        assert_eq!(
            get_stmt_attr(
                stmt,
                SQL_ATTR_CONCURRENCY,
                std::ptr::addr_of_mut!(concurrency).cast(),
                4,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(concurrency, SQL_CONCUR_LOCK as u32);

        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

/// Statement-level asynchronous execution through the real DLL: the
/// `SQLCompleteAsync` export, polling, the in-flight `HY010` gate, and
/// out-of-band `SQLCancel` against the mock's `async-hold-exec-direct` mode.
#[test]
fn async_execution_through_the_dll() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let temp = tempfile::tempdir().expect("tempdir");
    let _config = DriverConfigFixture::with_sidecar(mock.as_path());
    let report = temp.path().join("report.log");
    let release_file = temp.path().join("async-release");
    let env_guard = EnvGuard::new();
    env_guard.set("MOCK_SIDECAR_MODE", "async-hold-exec-direct");
    env_guard.set("MOCK_SIDECAR_REPORT", &report);
    env_guard.set(
        "MOCK_SIDECAR_ASYNC_RELEASE",
        release_file.to_str().expect("UTF-8 release path"),
    );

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
    let free_stmt: Symbol<'_, FreeStmtFn> =
        unsafe { library.get(b"SQLFreeStmt\0") }.expect("SQLFreeStmt");
    let set_stmt_attr: Symbol<'_, SetAttrFn> =
        unsafe { library.get(b"SQLSetStmtAttr\0") }.expect("SQLSetStmtAttr");
    let get_functions: Symbol<'_, GetFunctionsFn> =
        unsafe { library.get(b"SQLGetFunctions\0") }.expect("SQLGetFunctions");
    let get_connect_attr: Symbol<'_, GetAttrFn> =
        unsafe { library.get(b"SQLGetConnectAttr\0") }.expect("SQLGetConnectAttr");
    let cancel: Symbol<'_, CancelFn> = unsafe { library.get(b"SQLCancel\0") }.expect("SQLCancel");
    let complete_async: Symbol<'_, CompleteAsyncFn> =
        unsafe { library.get(b"SQLCompleteAsync\0") }.expect("SQLCompleteAsync");

    let report_count = |line: &str| -> usize {
        std::fs::read_to_string(&report)
            .unwrap_or_default()
            .lines()
            .filter(|candidate| *candidate == line)
            .count()
    };
    let wait_for_count = |line: &str, count: usize| {
        let deadline = Instant::now() + Duration::from_secs(3);
        while Instant::now() < deadline {
            if report_count(line) >= count {
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!(
            "mock never reported {line:?} {count} times:\n{}",
            std::fs::read_to_string(&report).unwrap_or_default()
        );
    };

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut other_stmt: SqlHandle = std::ptr::null_mut();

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
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut other_stmt), SQL_SUCCESS);

        // SQLGetFunctions reports SQLCompleteAsync (1551) supported, and the
        // export is callable.
        let mut supported: u16 = 0;
        assert_eq!(
            get_functions(dbc, SQL_API_SQLCOMPLETEASYNC, &mut supported),
            SQL_SUCCESS
        );
        assert_eq!(supported, SQL_TRUE);

        let mut async_code: SqlReturn = -99;
        // A null AsyncRetCodePtr is SQL_ERROR with no diagnostic; async OFF is
        // SQL_ERROR; a valid DBC handle is SQL_ERROR.
        assert_eq!(
            complete_async(SQL_HANDLE_STMT, stmt, std::ptr::null_mut()),
            SQL_ERROR
        );
        assert_eq!(
            complete_async(SQL_HANDLE_STMT, stmt, &mut async_code),
            SQL_ERROR
        );
        assert_eq!(
            complete_async(SQL_HANDLE_DBC, dbc, &mut async_code),
            SQL_ERROR
        );
        assert_eq!(
            complete_async(SQL_HANDLE_ENV, env, &mut async_code),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            complete_async(SQL_HANDLE_STMT, other_stmt, &mut async_code),
            SQL_ERROR
        );

        assert_eq!(
            set_stmt_attr(
                stmt,
                SQL_ATTR_ASYNC_ENABLE,
                SQL_ASYNC_ENABLE_ON as *mut c_void,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            complete_async(SQL_HANDLE_STMT, stmt, &mut async_code),
            SQL_NO_DATA
        );

        let mut query = b"select 1\0".to_vec();
        assert_eq!(
            exec_direct(stmt, query.as_mut_ptr(), -3),
            SQL_STILL_EXECUTING
        );
        wait_for_count("async-hold entered exec_direct", 1);

        // Allowed calls keep working while the operation is in flight.
        assert_eq!(
            complete_async(SQL_HANDLE_STMT, stmt, &mut async_code),
            SQL_SUCCESS
        );
        assert_eq!(async_code, SQL_STILL_EXECUTING);
        assert_ne!(
            diagnostic_return(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            SQL_ERROR,
            "SQLGetDiagRec is allowed while the operation is in flight"
        );
        // Another call on the in-flight connection is HY010.
        assert_eq!(exec_direct(other_stmt, query.as_mut_ptr(), -3), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, other_stmt),
            *b"HY010"
        );
        assert_eq!(fetch(stmt), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );
        // A forwarded connection attribute would need the occupied data slot.
        let mut access_mode: u32 = 0;
        let mut length: i32 = 0;
        assert_eq!(
            get_connect_attr(
                dbc,
                SQL_ATTR_ACCESS_MODE,
                (&mut access_mode as *mut u32).cast(),
                4,
                &mut length,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"HY010"
        );

        // Release the hold and complete through SQLCompleteAsync.
        std::fs::write(&release_file, b"release").expect("write release");
        let deadline = Instant::now() + Duration::from_secs(3);
        let final_code = loop {
            let rc = complete_async(SQL_HANDLE_STMT, stmt, &mut async_code);
            assert_eq!(rc, SQL_SUCCESS, "SQLCompleteAsync return");
            if async_code != SQL_STILL_EXECUTING {
                break async_code;
            }
            assert!(Instant::now() < deadline, "async exec did not complete");
            std::thread::sleep(Duration::from_millis(5));
        };
        assert_eq!(
            final_code,
            SQL_SUCCESS,
            "async exec completed with {final_code}; diag return {:?}",
            diagnostic_return(*get_diag_rec, SQL_HANDLE_STMT, stmt)
        );
        assert_eq!(
            complete_async(SQL_HANDLE_STMT, stmt, &mut async_code),
            SQL_NO_DATA
        );
        drop(std::fs::remove_file(&release_file));
        assert_eq!(free_stmt(stmt, SQL_CLOSE), SQL_SUCCESS);

        // A cancel during the hold completes the original operation with
        // SQL_ERROR/HY008 while the session stays usable.
        assert_eq!(
            exec_direct(stmt, query.as_mut_ptr(), -3),
            SQL_STILL_EXECUTING
        );
        wait_for_count("async-hold entered exec_direct", 2);
        assert_eq!(cancel(stmt), SQL_SUCCESS);
        let deadline = Instant::now() + Duration::from_secs(3);
        let cancelled_code = loop {
            let rc = complete_async(SQL_HANDLE_STMT, stmt, &mut async_code);
            assert_eq!(rc, SQL_SUCCESS, "cancelled SQLCompleteAsync return");
            if async_code != SQL_STILL_EXECUTING {
                break async_code;
            }
            assert!(Instant::now() < deadline, "cancel did not complete");
            std::thread::sleep(Duration::from_millis(5));
        };
        assert_eq!(cancelled_code, SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY008"
        );

        assert_eq!(free(SQL_HANDLE_STMT, other_stmt), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }

    env_guard.remove("MOCK_SIDECAR_MODE");
    env_guard.remove("MOCK_SIDECAR_REPORT");
    env_guard.remove("MOCK_SIDECAR_ASYNC_RELEASE");
}

/// `SQL_ATTR_APP_ROW_DESC`/`SQL_ATTR_APP_PARAM_DESC` accept an explicitly
/// allocated descriptor on the statement's connection, report it back through
/// `SQLGetStmtAttr`, and revert to the implicit descriptor for `SQL_NULL_DESC`.
#[test]
fn set_stmt_attr_app_descriptor_assignment_through_the_dll() {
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
    let set_stmt_attr: Symbol<'_, SetAttrFn> =
        unsafe { library.get(b"SQLSetStmtAttr\0") }.expect("SQLSetStmtAttr");
    let get_stmt_attr: Symbol<'_, GetAttrFn> =
        unsafe { library.get(b"SQLGetStmtAttr\0") }.expect("SQLGetStmtAttr");
    let set_desc_field: Symbol<'_, SetDescFieldFn> =
        unsafe { library.get(b"SQLSetDescField\0") }.expect("SQLSetDescField");
    let get_desc_field: Symbol<'_, GetDescFieldFn> =
        unsafe { library.get(b"SQLGetDescField\0") }.expect("SQLGetDescField");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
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

        assert_eq!(
            set_desc_field(desc, 0, SQL_DESC_ARRAY_SIZE, descriptor_integer(4), 0),
            SQL_SUCCESS
        );

        // The explicit descriptor associates with both application attributes.
        assert_eq!(
            set_stmt_attr(stmt, SQL_ATTR_APP_ROW_DESC, desc, 0),
            SQL_SUCCESS
        );
        assert_eq!(
            set_stmt_attr(stmt, SQL_ATTR_APP_PARAM_DESC, desc, 0),
            SQL_SUCCESS
        );

        for attribute in [SQL_ATTR_APP_ROW_DESC, SQL_ATTR_APP_PARAM_DESC] {
            let mut assigned: SqlHandle = std::ptr::null_mut();
            assert_eq!(
                get_stmt_attr(
                    stmt,
                    attribute,
                    (&mut assigned as *mut SqlHandle).cast(),
                    0,
                    std::ptr::null_mut(),
                ),
                SQL_SUCCESS
            );
            assert_eq!(assigned, desc, "attribute {attribute} handle");
            let mut array_size: usize = 0;
            assert_eq!(
                get_desc_field(
                    assigned,
                    0,
                    SQL_DESC_ARRAY_SIZE,
                    (&mut array_size as *mut usize).cast(),
                    0,
                    std::ptr::null_mut(),
                ),
                SQL_SUCCESS
            );
            assert_eq!(array_size, 4, "attribute {attribute} array size");
        }

        // SQL_NULL_DESC reverts both attributes to the implicit descriptors.
        assert_eq!(
            set_stmt_attr(stmt, SQL_ATTR_APP_ROW_DESC, std::ptr::null_mut(), 0),
            SQL_SUCCESS
        );
        assert_eq!(
            set_stmt_attr(stmt, SQL_ATTR_APP_PARAM_DESC, std::ptr::null_mut(), 0),
            SQL_SUCCESS
        );
        for attribute in [SQL_ATTR_APP_ROW_DESC, SQL_ATTR_APP_PARAM_DESC] {
            let mut implicit: SqlHandle = std::ptr::null_mut();
            assert_eq!(
                get_stmt_attr(
                    stmt,
                    attribute,
                    (&mut implicit as *mut SqlHandle).cast(),
                    0,
                    std::ptr::null_mut(),
                ),
                SQL_SUCCESS
            );
            assert!(!implicit.is_null(), "attribute {attribute} implicit handle");
            assert_ne!(implicit, desc, "attribute {attribute} reverted");
            let mut array_size: usize = 0;
            assert_eq!(
                get_desc_field(
                    implicit,
                    0,
                    SQL_DESC_ARRAY_SIZE,
                    (&mut array_size as *mut usize).cast(),
                    0,
                    std::ptr::null_mut(),
                ),
                SQL_SUCCESS
            );
            assert_eq!(array_size, 1, "attribute {attribute} implicit array size");
        }

        assert_eq!(free(SQL_HANDLE_DESC, desc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

/// `SQL_ATTR_ROW_BIND_TYPE` is stored in the ARD header and read back at
/// `SQLUINTEGER` width. A positive row size selects row-wise binding; negative
/// is `HY024`; a stored value above `SQLUINTEGER::MAX` reads back its low 32
/// bits. There is no prepared or open-cursor gate.
#[test]
fn set_stmt_attr_row_bind_type_through_the_dll() {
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
    let fetch: Symbol<'_, FetchFn> = unsafe { library.get(b"SQLFetch\0") }.expect("SQLFetch");
    let set_stmt_attr: Symbol<'_, SetAttrFn> =
        unsafe { library.get(b"SQLSetStmtAttr\0") }.expect("SQLSetStmtAttr");
    let get_stmt_attr: Symbol<'_, GetAttrFn> =
        unsafe { library.get(b"SQLGetStmtAttr\0") }.expect("SQLGetStmtAttr");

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

        // A fresh statement reads the column-wise default.
        assert_eq!(
            get_stmt_uinteger(*get_stmt_attr, stmt, SQL_ATTR_ROW_BIND_TYPE),
            (SQL_SUCCESS, 0)
        );

        assert_eq!(
            set_stmt_attr(stmt, SQL_ATTR_ROW_BIND_TYPE, 8usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(
            get_stmt_uinteger(*get_stmt_attr, stmt, SQL_ATTR_ROW_BIND_TYPE),
            (SQL_SUCCESS, 8)
        );

        assert_eq!(
            set_stmt_attr(stmt, SQL_ATTR_ROW_BIND_TYPE, std::ptr::null_mut(), 0),
            SQL_SUCCESS
        );
        assert_eq!(
            get_stmt_uinteger(*get_stmt_attr, stmt, SQL_ATTR_ROW_BIND_TYPE),
            (SQL_SUCCESS, 0)
        );

        // SQLUINTEGER::MAX round-trips unchanged.
        assert_eq!(
            set_stmt_attr(
                stmt,
                SQL_ATTR_ROW_BIND_TYPE,
                u32::MAX as usize as *mut c_void,
                0
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            get_stmt_uinteger(*get_stmt_attr, stmt, SQL_ATTR_ROW_BIND_TYPE),
            (SQL_SUCCESS, u32::MAX)
        );

        // One above SQLUINTEGER::MAX is stored, and the get writes only the low
        // 32 bits.
        assert_eq!(
            set_stmt_attr(
                stmt,
                SQL_ATTR_ROW_BIND_TYPE,
                (u32::MAX as usize + 1) as *mut c_void,
                0
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            get_stmt_uinteger(*get_stmt_attr, stmt, SQL_ATTR_ROW_BIND_TYPE),
            (SQL_SUCCESS, 0)
        );

        // A negative value is HY024 and leaves the stored header unchanged.
        assert_eq!(
            set_stmt_attr(stmt, SQL_ATTR_ROW_BIND_TYPE, (-1isize) as *mut c_void, 0),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY024"
        );
        assert_eq!(
            get_stmt_uinteger(*get_stmt_attr, stmt, SQL_ATTR_ROW_BIND_TYPE),
            (SQL_SUCCESS, 0)
        );

        // Prepared and open-cursor sets both succeed.
        let mut query = b"select customer_id from customers order by customer_id\0".to_vec();
        assert_eq!(prepare(stmt, query.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            set_stmt_attr(stmt, SQL_ATTR_ROW_BIND_TYPE, 16usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(exec_direct(stmt, query.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(
            set_stmt_attr(stmt, SQL_ATTR_ROW_BIND_TYPE, 32usize as *mut c_void, 0),
            SQL_SUCCESS
        );

        // A null output pointer writes nothing and succeeds.
        assert_eq!(
            get_stmt_attr(
                stmt,
                SQL_ATTR_ROW_BIND_TYPE,
                std::ptr::null_mut(),
                0,
                &mut length,
            ),
            SQL_SUCCESS
        );

        // Null, freed, and disconnected handles are SQL_INVALID_HANDLE.
        assert_eq!(
            set_stmt_attr(
                std::ptr::null_mut(),
                SQL_ATTR_ROW_BIND_TYPE,
                8usize as *mut c_void,
                0
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            get_stmt_uinteger(*get_stmt_attr, std::ptr::null_mut(), SQL_ATTR_ROW_BIND_TYPE).0,
            SQL_INVALID_HANDLE
        );

        let mut freed: SqlHandle = std::ptr::null_mut();
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut freed), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_STMT, freed), SQL_SUCCESS);
        assert_eq!(
            set_stmt_attr(freed, SQL_ATTR_ROW_BIND_TYPE, 8usize as *mut c_void, 0),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            get_stmt_uinteger(*get_stmt_attr, freed, SQL_ATTR_ROW_BIND_TYPE).0,
            SQL_INVALID_HANDLE
        );

        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(
            set_stmt_attr(stmt, SQL_ATTR_ROW_BIND_TYPE, 8usize as *mut c_void, 0),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            get_stmt_uinteger(*get_stmt_attr, stmt, SQL_ATTR_ROW_BIND_TYPE).0,
            SQL_INVALID_HANDLE
        );

        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

/// `SQL_ATTR_ROW_BIND_OFFSET_PTR` is stored in the ARD header as a pointer,
/// clears on a null set, and reads back at `SQLPOINTER` width. There is no
/// prepared or open-cursor gate.
#[test]
fn set_stmt_attr_row_bind_offset_ptr_through_the_dll() {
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
    let prepare: Symbol<'_, PrepareFn> =
        unsafe { library.get(b"SQLPrepare\0") }.expect("SQLPrepare");
    let exec_direct: Symbol<'_, ExecDirectFn> =
        unsafe { library.get(b"SQLExecDirect\0") }.expect("SQLExecDirect");
    let fetch: Symbol<'_, FetchFn> = unsafe { library.get(b"SQLFetch\0") }.expect("SQLFetch");
    let set_stmt_attr: Symbol<'_, SetAttrFn> =
        unsafe { library.get(b"SQLSetStmtAttr\0") }.expect("SQLSetStmtAttr");
    let get_stmt_attr: Symbol<'_, GetAttrFn> =
        unsafe { library.get(b"SQLGetStmtAttr\0") }.expect("SQLGetStmtAttr");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut length: i32 = 0;
    let mut offset: isize = 8;
    let offset_pointer = std::ptr::addr_of_mut!(offset).cast::<c_void>();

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

        // The default is the null pointer.
        assert_eq!(
            get_stmt_pointer(*get_stmt_attr, stmt, SQL_ATTR_ROW_BIND_OFFSET_PTR),
            (SQL_SUCCESS, std::ptr::null_mut())
        );

        // The address round-trips, and a null set clears it.
        assert_eq!(
            set_stmt_attr(stmt, SQL_ATTR_ROW_BIND_OFFSET_PTR, offset_pointer, 0),
            SQL_SUCCESS
        );
        assert_eq!(
            get_stmt_pointer(*get_stmt_attr, stmt, SQL_ATTR_ROW_BIND_OFFSET_PTR),
            (SQL_SUCCESS, offset_pointer)
        );
        assert_eq!(
            set_stmt_attr(stmt, SQL_ATTR_ROW_BIND_OFFSET_PTR, std::ptr::null_mut(), 0),
            SQL_SUCCESS
        );
        assert_eq!(
            get_stmt_pointer(*get_stmt_attr, stmt, SQL_ATTR_ROW_BIND_OFFSET_PTR),
            (SQL_SUCCESS, std::ptr::null_mut())
        );

        // Prepared and open-cursor sets succeed.
        let mut query = b"select customer_id from customers order by customer_id\0".to_vec();
        assert_eq!(prepare(stmt, query.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            set_stmt_attr(stmt, SQL_ATTR_ROW_BIND_OFFSET_PTR, offset_pointer, 0),
            SQL_SUCCESS
        );
        assert_eq!(exec_direct(stmt, query.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(
            set_stmt_attr(stmt, SQL_ATTR_ROW_BIND_OFFSET_PTR, std::ptr::null_mut(), 0),
            SQL_SUCCESS
        );

        // A null output pointer writes nothing and succeeds.
        assert_eq!(
            get_stmt_attr(
                stmt,
                SQL_ATTR_ROW_BIND_OFFSET_PTR,
                std::ptr::null_mut(),
                0,
                &mut length,
            ),
            SQL_SUCCESS
        );

        // Null, freed, and disconnected handles are SQL_INVALID_HANDLE.
        assert_eq!(
            set_stmt_attr(
                std::ptr::null_mut(),
                SQL_ATTR_ROW_BIND_OFFSET_PTR,
                offset_pointer,
                0
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            get_stmt_pointer(
                *get_stmt_attr,
                std::ptr::null_mut(),
                SQL_ATTR_ROW_BIND_OFFSET_PTR
            )
            .0,
            SQL_INVALID_HANDLE
        );

        let mut freed: SqlHandle = std::ptr::null_mut();
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut freed), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_STMT, freed), SQL_SUCCESS);
        assert_eq!(
            set_stmt_attr(freed, SQL_ATTR_ROW_BIND_OFFSET_PTR, offset_pointer, 0),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            get_stmt_pointer(*get_stmt_attr, freed, SQL_ATTR_ROW_BIND_OFFSET_PTR).0,
            SQL_INVALID_HANDLE
        );

        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(
            set_stmt_attr(stmt, SQL_ATTR_ROW_BIND_OFFSET_PTR, offset_pointer, 0),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            get_stmt_pointer(*get_stmt_attr, stmt, SQL_ATTR_ROW_BIND_OFFSET_PTR).0,
            SQL_INVALID_HANDLE
        );

        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

/// `SQLFetch` applies the row-wise bind offset to every bound data and
/// indicator address, reads the offset fresh on each call, and ignores it for
/// column-wise binding or when nothing is bound.
#[test]
fn fetch_applies_bind_offset_through_the_dll() {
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
    let bind_col: Symbol<'_, BindColFn> =
        unsafe { library.get(b"SQLBindCol\0") }.expect("SQLBindCol");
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

        let mut text = b"select name from customers order by customer_id\0".to_vec();
        let mut offset: isize = 8;
        let offset_pointer = std::ptr::addr_of_mut!(offset).cast::<c_void>();

        // Column-wise: the offset pointer is stored but neither applied nor
        // dereferenced.
        assert_eq!(exec_direct(stmt, text.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            set_stmt_attr(stmt, SQL_ATTR_ROW_BIND_OFFSET_PTR, offset_pointer, 0),
            SQL_SUCCESS
        );
        assert_eq!(
            set_stmt_attr(stmt, SQL_ATTR_ROW_BIND_TYPE, std::ptr::null_mut(), 0),
            SQL_SUCCESS
        );
        let mut buf = [0xAAu8; 128];
        let mut ind = [7isize; 3];
        assert_eq!(
            bind_col(
                stmt,
                1,
                SQL_C_CHAR,
                buf.as_mut_ptr().add(8).cast(),
                48,
                ind.as_mut_ptr().add(1),
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(&buf[8..14], b"Alice\0");
        assert_eq!(ind[1], 5);
        assert_eq!(&buf[..8], &[0xAA; 8]);
        assert_eq!(ind[0], 7);

        // Row-wise: row 1 has no element-size term, so only the offset shifts
        // the data and indicator addresses.
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(exec_direct(stmt, text.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            set_stmt_attr(stmt, SQL_ATTR_ROW_BIND_TYPE, 32usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        buf = [0xAAu8; 128];
        ind = [7isize; 3];
        assert_eq!(
            bind_col(
                stmt,
                1,
                SQL_C_CHAR,
                buf.as_mut_ptr().add(8).cast(),
                48,
                ind.as_mut_ptr().add(1),
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(&buf[16..22], b"Alice\0");
        assert_eq!(ind[2], 5);
        assert_eq!(&buf[8..16], &[0xAA; 8]);
        assert_eq!(ind[1], 7);

        // The offset cell is read fresh: zero before the next fetch uses the
        // bound addresses (Bob).
        offset = 0;
        assert_eq!(offset, 0);
        buf = [0xAAu8; 128];
        ind = [7isize; 3];
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(&buf[8..12], b"Bob\0");
        assert_eq!(ind[1], 3);

        // A new offset cell is dereferenced on the next fetch (Carol).
        let mut second: isize = 8;
        let second_pointer = std::ptr::addr_of_mut!(second).cast::<c_void>();
        assert_eq!(
            set_stmt_attr(stmt, SQL_ATTR_ROW_BIND_OFFSET_PTR, second_pointer, 0),
            SQL_SUCCESS
        );
        buf = [0xAAu8; 128];
        ind = [7isize; 3];
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(&buf[16..22], b"Carol\0");
        assert_eq!(ind[2], 5);

        // Clearing the pointer restores the bound addresses (Dan).
        assert_eq!(
            set_stmt_attr(stmt, SQL_ATTR_ROW_BIND_OFFSET_PTR, std::ptr::null_mut(), 0),
            SQL_SUCCESS
        );
        buf = [0xAAu8; 128];
        ind = [7isize; 3];
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(&buf[8..12], b"Dan\0");
        assert_eq!(ind[1], 3);

        // A NULL cell with offset 8 writes SQL_NULL_DATA at indicator + 8 and
        // leaves the data buffer untouched.
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        let mut null_query = b"select cast(null as int) as nullable_value\0".to_vec();
        assert_eq!(exec_direct(stmt, null_query.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            bind_col(
                stmt,
                1,
                SQL_C_SLONG,
                buf.as_mut_ptr().add(8).cast(),
                0,
                ind.as_mut_ptr().add(1),
            ),
            SQL_SUCCESS
        );
        let mut null_offset: isize = 8;
        assert_eq!(
            set_stmt_attr(
                stmt,
                SQL_ATTR_ROW_BIND_OFFSET_PTR,
                std::ptr::addr_of_mut!(null_offset).cast(),
                0
            ),
            SQL_SUCCESS
        );
        buf = [0xAAu8; 128];
        ind = [7isize; 3];
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(ind[2], SQL_NULL_DATA);
        assert_eq!(buf, [0xAAu8; 128]);

        // A truncated character value with offset 8 writes at data + 8 and
        // still returns 01004.
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(exec_direct(stmt, text.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            bind_col(
                stmt,
                1,
                SQL_C_CHAR,
                buf.as_mut_ptr().add(8).cast(),
                3,
                ind.as_mut_ptr().add(1),
            ),
            SQL_SUCCESS
        );
        let mut truncation_offset: isize = 8;
        assert_eq!(
            set_stmt_attr(
                stmt,
                SQL_ATTR_ROW_BIND_OFFSET_PTR,
                std::ptr::addr_of_mut!(truncation_offset).cast(),
                0
            ),
            SQL_SUCCESS
        );
        buf = [0xAAu8; 128];
        ind = [7isize; 3];
        assert_eq!(fetch(stmt), SQL_SUCCESS_WITH_INFO);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"01004"
        );
        assert_eq!(&buf[16..19], b"Al\0");
        assert_eq!(ind[2], 5);

        // A non-null offset with nothing bound is not dereferenced: the pointer
        // is deliberately invalid.
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(exec_direct(stmt, text.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            bind_col(
                stmt,
                1,
                SQL_C_CHAR,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            set_stmt_attr(
                stmt,
                SQL_ATTR_ROW_BIND_OFFSET_PTR,
                std::ptr::dangling_mut::<c_void>(),
                0
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_SUCCESS);

        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

/// The wide statement-attribute forms store the same row bind type and bind
/// offset pointer as ANSI, including the `HY024` negative case.
#[test]
fn wide_stmt_attr_bind_attributes_through_the_dll() {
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
    let set_stmt_attr_w: Symbol<'_, SetAttrFn> =
        unsafe { library.get(b"SQLSetStmtAttrW\0") }.expect("SQLSetStmtAttrW");
    let get_stmt_attr_w: Symbol<'_, GetAttrFn> =
        unsafe { library.get(b"SQLGetStmtAttrW\0") }.expect("SQLGetStmtAttrW");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut offset: isize = 8;
    let offset_pointer = std::ptr::addr_of_mut!(offset).cast::<c_void>();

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
            get_stmt_uinteger(*get_stmt_attr_w, stmt, SQL_ATTR_ROW_BIND_TYPE),
            (SQL_SUCCESS, 0)
        );
        assert_eq!(
            set_stmt_attr_w(stmt, SQL_ATTR_ROW_BIND_TYPE, 8usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(
            get_stmt_uinteger(*get_stmt_attr_w, stmt, SQL_ATTR_ROW_BIND_TYPE),
            (SQL_SUCCESS, 8)
        );

        assert_eq!(
            set_stmt_attr_w(stmt, SQL_ATTR_ROW_BIND_TYPE, (-1isize) as *mut c_void, 0),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY024"
        );
        assert_eq!(
            get_stmt_uinteger(*get_stmt_attr_w, stmt, SQL_ATTR_ROW_BIND_TYPE),
            (SQL_SUCCESS, 8)
        );

        assert_eq!(
            get_stmt_pointer(*get_stmt_attr_w, stmt, SQL_ATTR_ROW_BIND_OFFSET_PTR),
            (SQL_SUCCESS, std::ptr::null_mut())
        );
        assert_eq!(
            set_stmt_attr_w(stmt, SQL_ATTR_ROW_BIND_OFFSET_PTR, offset_pointer, 0),
            SQL_SUCCESS
        );
        assert_eq!(
            get_stmt_pointer(*get_stmt_attr_w, stmt, SQL_ATTR_ROW_BIND_OFFSET_PTR),
            (SQL_SUCCESS, offset_pointer)
        );
        assert_eq!(
            set_stmt_attr_w(stmt, SQL_ATTR_ROW_BIND_OFFSET_PTR, std::ptr::null_mut(), 0),
            SQL_SUCCESS
        );
        assert_eq!(
            get_stmt_pointer(*get_stmt_attr_w, stmt, SQL_ATTR_ROW_BIND_OFFSET_PTR),
            (SQL_SUCCESS, std::ptr::null_mut())
        );

        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

/// The four wide attribute forms through the real DLL.
///
/// Only `SQL_ATTR_CURRENT_CATALOG` is character-valued. Its Set `StringLength`
/// and Get `BufferLength`/`StringLengthPtr` count **bytes** (reference rule),
/// so the ASCII case passing 14 bytes for `"catalog"` proves the unit. The
/// statement forms are behaviorally ANSI, and integer attributes ignore
/// `BufferLength`.
#[test]
fn wide_attributes_through_the_dll() {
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
    let num_result_cols: Symbol<'_, NumResultColsFn> =
        unsafe { library.get(b"SQLNumResultCols\0") }.expect("SQLNumResultCols");
    let close_cursor: Symbol<'_, CloseCursorFn> =
        unsafe { library.get(b"SQLCloseCursor\0") }.expect("SQLCloseCursor");
    let get_functions: Symbol<'_, GetFunctionsFn> =
        unsafe { library.get(b"SQLGetFunctions\0") }.expect("SQLGetFunctions");
    let set_connect_attr: Symbol<'_, SetAttrFn> =
        unsafe { library.get(b"SQLSetConnectAttr\0") }.expect("SQLSetConnectAttr");
    let get_connect_attr: Symbol<'_, GetAttrFn> =
        unsafe { library.get(b"SQLGetConnectAttr\0") }.expect("SQLGetConnectAttr");
    let set_connect_attr_w: Symbol<'_, SetAttrFn> =
        unsafe { library.get(b"SQLSetConnectAttrW\0") }.expect("SQLSetConnectAttrW");
    let get_connect_attr_w: Symbol<'_, GetAttrFn> =
        unsafe { library.get(b"SQLGetConnectAttrW\0") }.expect("SQLGetConnectAttrW");
    let set_stmt_attr_w: Symbol<'_, SetAttrFn> =
        unsafe { library.get(b"SQLSetStmtAttrW\0") }.expect("SQLSetStmtAttrW");
    let get_stmt_attr_w: Symbol<'_, GetAttrFn> =
        unsafe { library.get(b"SQLGetStmtAttrW\0") }.expect("SQLGetStmtAttrW");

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

        // Step 1: integer attributes round-trip through the wide forms with
        // the ANSI widths. They are forwarded by the sidecar, so they also
        // work pre-connect.
        assert_eq!(
            set_connect_attr_w(
                dbc,
                SQL_ATTR_ACCESS_MODE,
                SQL_MODE_READ_ONLY as *mut c_void,
                0,
            ),
            SQL_SUCCESS
        );
        let mut access_mode: u32 = 0;
        assert_eq!(
            get_connect_attr_w(
                dbc,
                SQL_ATTR_ACCESS_MODE,
                std::ptr::addr_of_mut!(access_mode).cast(),
                4,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(access_mode, SQL_MODE_READ_ONLY as u32);
        assert_eq!(
            set_connect_attr_w(dbc, SQL_ATTR_LOGIN_TIMEOUT, 30usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        let mut login_timeout: u32 = 0;
        assert_eq!(
            get_connect_attr_w(
                dbc,
                SQL_ATTR_LOGIN_TIMEOUT,
                std::ptr::addr_of_mut!(login_timeout).cast(),
                4,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(login_timeout, 30);
        assert_eq!(
            set_connect_attr_w(dbc, SQL_ATTR_CONNECTION_TIMEOUT, 15usize as *mut c_void, 0,),
            SQL_SUCCESS
        );
        let mut connection_timeout: u32 = 0;
        assert_eq!(
            get_connect_attr_w(
                dbc,
                SQL_ATTR_CONNECTION_TIMEOUT,
                std::ptr::addr_of_mut!(connection_timeout).cast(),
                4,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(connection_timeout, 15);
        // Quiet mode is a pointer-width attribute.
        assert_eq!(
            set_connect_attr_w(dbc, SQL_ATTR_QUIET_MODE, 0x1234usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        let mut quiet_mode: usize = 0;
        assert_eq!(
            get_connect_attr_w(
                dbc,
                SQL_ATTR_QUIET_MODE,
                std::ptr::addr_of_mut!(quiet_mode).cast(),
                std::mem::size_of::<usize>() as i32,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(quiet_mode, 0x1234);

        // Connect, then allocate a statement for the later sections.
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

        // Step 2: the catalog length is bytes. `"catalog"` is seven ASCII
        // units, i.e. 14 bytes; a unit reading would consume 14 units.
        let mut ascii_catalog = wide("catalog");
        assert_eq!(
            set_connect_attr_w(
                dbc,
                SQL_ATTR_CURRENT_CATALOG,
                ascii_catalog.as_mut_ptr().cast(),
                14,
            ),
            SQL_SUCCESS
        );
        let mut catalog_output = [0xFFFFu16; 16];
        let mut catalog_length: i32 = -1;
        assert_eq!(
            get_connect_attr_w(
                dbc,
                SQL_ATTR_CURRENT_CATALOG,
                catalog_output.as_mut_ptr().cast(),
                32,
                &mut catalog_length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(catalog_length, 14);
        assert_eq!(&catalog_output[..8], wide("catalog").as_slice());

        // Step 3: non-ASCII round-trips byte-for-byte. `"数据库"` is three
        // units (six bytes); `"a😀b"` is four units (eight bytes).
        let mut cjk_catalog = wide("数据库");
        assert_eq!(
            set_connect_attr_w(
                dbc,
                SQL_ATTR_CURRENT_CATALOG,
                cjk_catalog.as_mut_ptr().cast(),
                6,
            ),
            SQL_SUCCESS
        );
        catalog_output = [0xFFFFu16; 16];
        assert_eq!(
            get_connect_attr_w(
                dbc,
                SQL_ATTR_CURRENT_CATALOG,
                catalog_output.as_mut_ptr().cast(),
                16,
                &mut catalog_length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(catalog_length, 6);
        assert_eq!(&catalog_output[..4], wide("数据库").as_slice());

        let mut emoji_catalog = wide("a😀b");
        assert_eq!(
            set_connect_attr_w(
                dbc,
                SQL_ATTR_CURRENT_CATALOG,
                emoji_catalog.as_mut_ptr().cast(),
                8,
            ),
            SQL_SUCCESS
        );
        catalog_output = [0xFFFFu16; 16];
        assert_eq!(
            get_connect_attr_w(
                dbc,
                SQL_ATTR_CURRENT_CATALOG,
                catalog_output.as_mut_ptr().cast(),
                16,
                &mut catalog_length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(catalog_length, 8);
        assert_eq!(&catalog_output[..5], wide("a😀b").as_slice());

        // Step 4: an attribute never set returns SQL_NO_DATA and writes
        // nothing. A second, fresh DBC has no recorded catalog.
        let mut fresh_dbc: SqlHandle = std::ptr::null_mut();
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut fresh_dbc), SQL_SUCCESS);
        let mut untouched = [0xABCDu16; 8];
        let mut untouched_length: i32 = -1;
        assert_eq!(
            get_connect_attr_w(
                fresh_dbc,
                SQL_ATTR_CURRENT_CATALOG,
                untouched.as_mut_ptr().cast(),
                16,
                &mut untouched_length,
            ),
            SQL_NO_DATA
        );
        assert!(untouched.iter().all(|&unit| unit == 0xABCD));
        assert_eq!(untouched_length, -1);
        assert_eq!(free(SQL_HANDLE_DBC, fresh_dbc), SQL_SUCCESS);

        // Step 5: a null catalog pointer is HY009; any other negative byte
        // length is HY090. The recorded catalog is unchanged.
        assert_eq!(
            set_connect_attr_w(dbc, SQL_ATTR_CURRENT_CATALOG, std::ptr::null_mut(), 0),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"HY009"
        );
        let mut short_catalog = wide("x");
        assert_eq!(
            set_connect_attr_w(
                dbc,
                SQL_ATTR_CURRENT_CATALOG,
                short_catalog.as_mut_ptr().cast(),
                -5,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"HY090"
        );
        catalog_output = [0xFFFFu16; 16];
        assert_eq!(
            get_connect_attr_w(
                dbc,
                SQL_ATTR_CURRENT_CATALOG,
                catalog_output.as_mut_ptr().cast(),
                16,
                &mut catalog_length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(catalog_length, 8);
        assert_eq!(&catalog_output[..5], wide("a😀b").as_slice());

        // Step 6: an odd byte count is HY090 (documented reference gap).
        assert_eq!(
            set_connect_attr_w(
                dbc,
                SQL_ATTR_CURRENT_CATALOG,
                ascii_catalog.as_mut_ptr().cast(),
                3,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"HY090"
        );

        // Step 7: an even truncation keeps `BufferLength - 2` bytes of whole
        // units and reports the untruncated byte count with 01004.
        let mut abcdef = wide("abcdef");
        assert_eq!(
            set_connect_attr_w(
                dbc,
                SQL_ATTR_CURRENT_CATALOG,
                abcdef.as_mut_ptr().cast(),
                12,
            ),
            SQL_SUCCESS
        );
        let mut truncation = [0xFFFFu16; 8];
        assert_eq!(
            get_connect_attr_w(
                dbc,
                SQL_ATTR_CURRENT_CATALOG,
                truncation.as_mut_ptr().cast(),
                6,
                &mut catalog_length,
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"01004"
        );
        assert_eq!(catalog_length, 12);
        assert_eq!(&truncation[..3], &[b'a' as u16, b'b' as u16, 0]);

        // Step 8: pair-safe truncation drops the split high surrogate.
        assert_eq!(
            set_connect_attr_w(
                dbc,
                SQL_ATTR_CURRENT_CATALOG,
                emoji_catalog.as_mut_ptr().cast(),
                8,
            ),
            SQL_SUCCESS
        );
        truncation = [0xFFFFu16; 8];
        assert_eq!(
            get_connect_attr_w(
                dbc,
                SQL_ATTR_CURRENT_CATALOG,
                truncation.as_mut_ptr().cast(),
                6,
                &mut catalog_length,
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"01004"
        );
        assert_eq!(catalog_length, 8);
        assert_eq!(&truncation[..3], &[b'a' as u16, 0, 0xFFFF]);

        // Step 9: an exact fit copies every unit and succeeds.
        let mut abc = wide("abc");
        assert_eq!(
            set_connect_attr_w(dbc, SQL_ATTR_CURRENT_CATALOG, abc.as_mut_ptr().cast(), 6,),
            SQL_SUCCESS
        );
        let mut exact = [0xFFFFu16; 8];
        assert_eq!(
            get_connect_attr_w(
                dbc,
                SQL_ATTR_CURRENT_CATALOG,
                exact.as_mut_ptr().cast(),
                8,
                &mut catalog_length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(catalog_length, 6);
        assert_eq!(&exact[..4], wide("abc").as_slice());

        // Step 10: an odd buffer is HY090 with nothing written; a zero buffer
        // writes no text but still reports the length.
        let mut odd_buffer = [0xABCDu16; 8];
        catalog_length = -7;
        assert_eq!(
            get_connect_attr_w(
                dbc,
                SQL_ATTR_CURRENT_CATALOG,
                odd_buffer.as_mut_ptr().cast(),
                5,
                &mut catalog_length,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"HY090"
        );
        assert!(odd_buffer.iter().all(|&unit| unit == 0xABCD));
        assert_eq!(catalog_length, -7);
        let mut zero_buffer = [0xABCDu16; 4];
        catalog_length = -7;
        assert_eq!(
            get_connect_attr_w(
                dbc,
                SQL_ATTR_CURRENT_CATALOG,
                zero_buffer.as_mut_ptr().cast(),
                0,
                &mut catalog_length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(catalog_length, 6);
        assert!(zero_buffer.iter().all(|&unit| unit == 0xABCD));

        // Step 11: a null output pointer writes no text but reports the
        // length after the buffer-length check.
        catalog_length = -7;
        assert_eq!(
            get_connect_attr_w(
                dbc,
                SQL_ATTR_CURRENT_CATALOG,
                std::ptr::null_mut(),
                0,
                &mut catalog_length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(catalog_length, 6);

        // Step 12: integer attributes ignore BufferLength, including -7.
        let mut wide_access_mode: u32 = 0;
        assert_eq!(
            get_connect_attr_w(
                dbc,
                SQL_ATTR_ACCESS_MODE,
                std::ptr::addr_of_mut!(wide_access_mode).cast(),
                -7,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(wide_access_mode, SQL_MODE_READ_ONLY as u32);
        assert_eq!(
            set_stmt_attr_w(stmt, SQL_ATTR_MAX_ROWS, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        let mut max_rows: usize = 0;
        assert_eq!(
            get_stmt_attr_w(
                stmt,
                SQL_ATTR_MAX_ROWS,
                std::ptr::addr_of_mut!(max_rows).cast(),
                -7,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(max_rows, 3);

        // Step 13: the connection error map is shared with ANSI.
        assert_eq!(
            set_connect_attr_w(dbc, SQL_ATTR_ACCESS_MODE, 99usize as *mut c_void, 0,),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"HY024"
        );
        assert_eq!(
            set_connect_attr_w(
                dbc,
                SQL_ATTR_METADATA_ID,
                SQL_METADATA_ID_ON as *mut c_void,
                0,
            ),
            SQL_SUCCESS
        );
        let mut metadata: u32 = u32::MAX;
        assert_eq!(
            get_connect_attr_w(
                dbc,
                SQL_ATTR_METADATA_ID,
                std::ptr::addr_of_mut!(metadata).cast(),
                4,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(metadata, 1);
        assert_eq!(
            set_connect_attr_w(dbc, 0x7FFF, std::ptr::null_mut(), 0),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"HY092"
        );
        assert_eq!(
            set_connect_attr_w(dbc, SQL_ATTR_AUTO_IPD, std::ptr::null_mut(), 0),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"HY092"
        );

        // Step 14: statement set/get and the error map.
        assert_eq!(
            set_stmt_attr_w(stmt, SQL_ATTR_MAX_ROWS, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        max_rows = 0;
        assert_eq!(
            get_stmt_attr_w(
                stmt,
                SQL_ATTR_MAX_ROWS,
                std::ptr::addr_of_mut!(max_rows).cast(),
                std::mem::size_of::<usize>() as i32,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(max_rows, 3);
        assert_eq!(
            set_stmt_attr_w(stmt, SQL_ATTR_ROW_ARRAY_SIZE, std::ptr::null_mut(), 0),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY024"
        );
        assert_eq!(
            set_stmt_attr_w(stmt, SQL_ATTR_ROW_ARRAY_SIZE, 2usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        let mut row_array_size: usize = 0;
        assert_eq!(
            get_stmt_attr_w(
                stmt,
                SQL_ATTR_ROW_ARRAY_SIZE,
                std::ptr::addr_of_mut!(row_array_size).cast(),
                std::mem::size_of::<usize>() as i32,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(row_array_size, 2);
        assert_eq!(
            set_stmt_attr_w(stmt, SQL_ATTR_QUERY_TIMEOUT, 5usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        let mut query_timeout: usize = 0;
        assert_eq!(
            get_stmt_attr_w(
                stmt,
                SQL_ATTR_QUERY_TIMEOUT,
                std::ptr::addr_of_mut!(query_timeout).cast(),
                std::mem::size_of::<usize>() as i32,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(query_timeout, 5, "a positive query timeout is read back");
        assert_eq!(
            set_stmt_attr_w(stmt, SQL_ATTR_QUERY_TIMEOUT, std::ptr::null_mut(), 0,),
            SQL_SUCCESS
        );
        // The host-owned bookmark gate is shared with ANSI (ADR 0010 decision
        // 12): 1 and 2 round-trip. NOSCAN round-trips and an unimplemented get
        // is HYC00.
        let mut noscan: u32 = u32::MAX;
        assert_eq!(
            set_stmt_attr_w(stmt, SQL_ATTR_NOSCAN, SQL_NOSCAN_ON as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(
            get_stmt_attr_w(
                stmt,
                SQL_ATTR_NOSCAN,
                std::ptr::addr_of_mut!(noscan).cast(),
                4,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(noscan, SQL_NOSCAN_ON as u32);
        let mut bookmarks: SQLULEN = 0;
        assert_eq!(
            set_stmt_attr_w(stmt, SQL_ATTR_USE_BOOKMARKS, SQL_UB_ON as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(
            get_stmt_attr_w(
                stmt,
                SQL_ATTR_USE_BOOKMARKS,
                std::ptr::addr_of_mut!(bookmarks).cast(),
                std::mem::size_of::<SQLULEN>() as i32,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(bookmarks, 1);
        assert_eq!(
            set_stmt_attr_w(stmt, SQL_ATTR_USE_BOOKMARKS, 2usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(
            get_stmt_attr_w(
                stmt,
                SQL_ATTR_USE_BOOKMARKS,
                std::ptr::addr_of_mut!(bookmarks).cast(),
                std::mem::size_of::<SQLULEN>() as i32,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(bookmarks, 2);
        metadata = 0;
        assert_eq!(
            get_stmt_attr_w(
                stmt,
                SQL_ATTR_METADATA_ID,
                std::ptr::addr_of_mut!(metadata).cast(),
                4,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(metadata, 1, "the statement inherits the connection value");
        assert_eq!(
            set_stmt_attr_w(stmt, SQL_ATTR_METADATA_ID, std::ptr::null_mut(), 0),
            SQL_SUCCESS
        );
        metadata = 1;
        assert_eq!(
            get_stmt_attr_w(
                stmt,
                SQL_ATTR_METADATA_ID,
                std::ptr::addr_of_mut!(metadata).cast(),
                4,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(metadata, 0);
        assert_eq!(
            set_stmt_attr_w(stmt, SQL_ATTR_METADATA_ID, 2usize as *mut c_void, 0),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY024"
        );
        assert_eq!(
            set_stmt_attr_w(stmt, 0x7FFF, std::ptr::null_mut(), 0),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY092"
        );
        assert_eq!(
            set_stmt_attr_w(stmt, SQL_ATTR_ROW_NUMBER, 2usize as *mut c_void, 0),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY092"
        );

        // Step 15: an open cursor makes the four cursor-shaping sets and a
        // catalog set 24000, and the cursor is untouched.
        let mut query = b"select customer_id, name from customers order by customer_id\0".to_vec();
        assert_eq!(exec_direct(stmt, query.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            set_stmt_attr_w(stmt, SQL_ATTR_CURSOR_TYPE, std::ptr::null_mut(), 0),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"24000"
        );
        assert_eq!(
            set_connect_attr_w(
                dbc,
                SQL_ATTR_CURRENT_CATALOG,
                ascii_catalog.as_mut_ptr().cast(),
                14,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"24000"
        );
        let mut column_count: i16 = -1;
        assert_eq!(num_result_cols(stmt, &mut column_count), SQL_SUCCESS);
        assert_eq!(column_count, 2);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // Step 16: a prepared statement makes the cursor-shaping sets HY011,
        // and packet size is HY011 after the connection opens.
        let mut prepare_text = b"select customer_id from customers order by customer_id\0".to_vec();
        assert_eq!(prepare(stmt, prepare_text.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            set_stmt_attr_w(stmt, SQL_ATTR_CONCURRENCY, std::ptr::null_mut(), 0),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY011"
        );
        assert_eq!(
            set_connect_attr_w(dbc, SQL_ATTR_PACKET_SIZE, std::ptr::null_mut(), 0),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"HY011"
        );

        // Step 17: the ANSI forms produce the same ASCII catalog and integer
        // results.
        let mut parity_catalog = b"parity\0".to_vec();
        assert_eq!(
            set_connect_attr(
                dbc,
                SQL_ATTR_CURRENT_CATALOG,
                parity_catalog.as_mut_ptr().cast(),
                -3,
            ),
            SQL_SUCCESS
        );
        let mut ansi_buffer = [0u8; 16];
        let mut ansi_length: i32 = 0;
        assert_eq!(
            get_connect_attr(
                dbc,
                SQL_ATTR_CURRENT_CATALOG,
                ansi_buffer.as_mut_ptr().cast(),
                16,
                &mut ansi_length,
            ),
            SQL_SUCCESS
        );
        let mut wide_buffer = [0xFFFFu16; 16];
        let mut wide_length: i32 = 0;
        assert_eq!(
            get_connect_attr_w(
                dbc,
                SQL_ATTR_CURRENT_CATALOG,
                wide_buffer.as_mut_ptr().cast(),
                32,
                &mut wide_length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(ansi_length, 6);
        // UTF-16LE: six units, twelve bytes.
        assert_eq!(wide_length, 12);
        assert_eq!(&ansi_buffer[..7], b"parity\0");
        assert_eq!(&wide_buffer[..7], wide("parity").as_slice());
        let mut ansi_access: u32 = 0;
        assert_eq!(
            get_connect_attr(
                dbc,
                SQL_ATTR_ACCESS_MODE,
                std::ptr::addr_of_mut!(ansi_access).cast(),
                4,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(ansi_access, wide_access_mode);

        // Step 18: the wide symbols share their ANSI function ids.
        for function_id in [1007u16, 1014, 1016, 1020] {
            let mut supported: u16 = 0;
            assert_eq!(get_functions(dbc, function_id, &mut supported), SQL_SUCCESS);
            assert_eq!(supported, SQL_TRUE);
        }

        // Step 19: invalid handles. Null and a DBC token used as a statement
        // handle are SQL_INVALID_HANDLE.
        assert_eq!(
            set_connect_attr_w(
                std::ptr::null_mut(),
                SQL_ATTR_ACCESS_MODE,
                SQL_MODE_READ_ONLY as *mut c_void,
                0,
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            get_connect_attr_w(
                std::ptr::null_mut(),
                SQL_ATTR_ACCESS_MODE,
                std::ptr::null_mut(),
                4,
                std::ptr::null_mut(),
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            set_stmt_attr_w(
                std::ptr::null_mut(),
                SQL_ATTR_MAX_ROWS,
                std::ptr::null_mut(),
                0,
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            get_stmt_attr_w(
                std::ptr::null_mut(),
                SQL_ATTR_MAX_ROWS,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            set_stmt_attr_w(dbc, SQL_ATTR_MAX_ROWS, std::ptr::null_mut(), 0),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            get_stmt_attr_w(
                dbc,
                SQL_ATTR_MAX_ROWS,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_INVALID_HANDLE
        );

        // A freed statement and a statement behind a disconnected connection
        // are both invalid; the connection forms still work after disconnect.
        let mut second_stmt: SqlHandle = std::ptr::null_mut();
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut second_stmt), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!(
            set_stmt_attr_w(stmt, SQL_ATTR_MAX_ROWS, std::ptr::null_mut(), 0),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            get_stmt_attr_w(
                stmt,
                SQL_ATTR_MAX_ROWS,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(
            set_stmt_attr_w(second_stmt, SQL_ATTR_MAX_ROWS, std::ptr::null_mut(), 0),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            get_stmt_attr_w(
                second_stmt,
                SQL_ATTR_MAX_ROWS,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_INVALID_HANDLE
        );
        let mut disconnected_access: u32 = 0;
        assert_eq!(
            get_connect_attr_w(
                dbc,
                SQL_ATTR_ACCESS_MODE,
                std::ptr::addr_of_mut!(disconnected_access).cast(),
                4,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(disconnected_access, SQL_MODE_READ_ONLY as u32);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(
            set_connect_attr_w(dbc, SQL_ATTR_ACCESS_MODE, std::ptr::null_mut(), 0),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            get_connect_attr_w(
                dbc,
                SQL_ATTR_ACCESS_MODE,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

/// `SQLSetCursorName` through the real DLL: the host-local name/state rules
/// the Driver Manager screens in the capture. A name is stored and renamed; an
/// executed statement is `24000`; an empty, reserved-prefix, or over-long name
/// is `34000`; a duplicate across statements (bare, case-insensitive) is
/// `3C000`; an explicit `NameLength` selects that prefix; a null pointer is
/// `HY009` and a negative non-`SQL_NTS` length is `HY090`; the name survives
/// cursor close and is released when the statement is freed; a null or stale
/// handle is `SQL_INVALID_HANDLE`.
#[test]
fn set_cursor_name_through_the_dll() {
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
    let close_cursor: Symbol<'_, CloseCursorFn> =
        unsafe { library.get(b"SQLCloseCursor\0") }.expect("SQLCloseCursor");
    let set_cursor_name: Symbol<'_, SetCursorNameFn> =
        unsafe { library.get(b"SQLSetCursorName\0") }.expect("SQLSetCursorName");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut stmt2: SqlHandle = std::ptr::null_mut();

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
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt2), SQL_SUCCESS);

        // An allocated statement accepts a name, and a rename replaces it.
        assert_eq!(
            set_name(*set_cursor_name, stmt, &mut b"first_name\0".to_vec(), -3),
            SQL_SUCCESS
        );
        assert_eq!(
            set_name(*set_cursor_name, stmt, &mut b"second_name\0".to_vec(), -3),
            SQL_SUCCESS
        );

        // A duplicate on another statement is 3C000, bare names compare
        // ASCII case-insensitively, and a distinct name succeeds.
        assert_eq!(
            set_name(*set_cursor_name, stmt2, &mut b"second_name\0".to_vec(), -3),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt2),
            *b"3C000"
        );
        assert_eq!(
            set_name(*set_cursor_name, stmt2, &mut b"SECOND_NAME\0".to_vec(), -3),
            SQL_ERROR
        );
        assert_eq!(
            set_name(*set_cursor_name, stmt2, &mut b"other_name\0".to_vec(), -3),
            SQL_SUCCESS
        );

        // Reserved prefixes are 34000 and leave the previous name in place:
        // stmt still owns "second_name", so stmt2 cannot take it.
        for invalid in [b"SQLCURprobe\0".as_slice(), b"sql_curprobe\0".as_slice()] {
            let mut buffer = invalid.to_vec();
            assert_eq!(set_name(*set_cursor_name, stmt, &mut buffer, -3), SQL_ERROR);
            assert_eq!(
                diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
                *b"34000"
            );
        }
        assert_eq!(
            set_name(*set_cursor_name, stmt2, &mut b"second_name\0".to_vec(), -3),
            SQL_ERROR
        );

        // An empty name is 34000; a null pointer is HY009; a negative length
        // other than SQL_NTS is HY090.
        assert_eq!(
            set_name(*set_cursor_name, stmt, &mut b"\0".to_vec(), 0),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"34000"
        );
        assert_eq!(set_cursor_name(stmt, std::ptr::null_mut(), -3), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY009"
        );
        assert_eq!(
            set_name(
                *set_cursor_name,
                stmt,
                &mut b"negative_length\0".to_vec(),
                -4
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );

        // 128 characters succeed; 129 are 34000 (never truncation).
        let maximum = format!("{}\0", "c".repeat(128));
        assert_eq!(
            set_name(*set_cursor_name, stmt, &mut maximum.into_bytes(), -3),
            SQL_SUCCESS
        );
        let over_long = format!("{}\0", "c".repeat(129));
        assert_eq!(
            set_name(*set_cursor_name, stmt, &mut over_long.into_bytes(), -3),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"34000"
        );

        // An explicit NameLength selects that prefix: "prefix" is stored, so
        // stmt2's "prefix" is a duplicate even though stmt2 holds "other_name".
        assert_eq!(
            set_name(*set_cursor_name, stmt, &mut b"prefix_length\0".to_vec(), 6),
            SQL_SUCCESS
        );
        assert_eq!(
            set_name(*set_cursor_name, stmt2, &mut b"prefix\0".to_vec(), -3),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt2),
            *b"3C000"
        );

        // An executed statement is 24000; closing the cursor makes it settable
        // again, and the name survives the close.
        let mut query = b"select customer_id from customers order by customer_id\0".to_vec();
        assert_eq!(exec_direct(stmt2, query.as_mut_ptr(), -3), SQL_SUCCESS);
        // A fetched row (a positioned cursor) is also 24000.
        assert_eq!(fetch(stmt2), SQL_SUCCESS);
        assert_eq!(
            set_name(
                *set_cursor_name,
                stmt2,
                &mut b"after_execute\0".to_vec(),
                -3
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt2),
            *b"24000"
        );
        assert_eq!(close_cursor(stmt2), SQL_SUCCESS);
        assert_eq!(
            set_name(*set_cursor_name, stmt2, &mut b"after_close\0".to_vec(), -3),
            SQL_SUCCESS
        );

        // Freeing the statement releases its name for another statement.
        assert_eq!(
            set_name(*set_cursor_name, stmt, &mut b"released_name\0".to_vec(), -3),
            SQL_SUCCESS
        );
        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!(
            set_name(
                *set_cursor_name,
                stmt2,
                &mut b"released_name\0".to_vec(),
                -3
            ),
            SQL_SUCCESS
        );

        // A stale handle and a null handle are SQL_INVALID_HANDLE.
        assert_eq!(
            set_name(*set_cursor_name, stmt, &mut b"stale\0".to_vec(), -3),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            set_name(
                *set_cursor_name,
                std::ptr::null_mut(),
                &mut b"null\0".to_vec(),
                -3
            ),
            SQL_INVALID_HANDLE
        );

        assert_eq!(free(SQL_HANDLE_STMT, stmt2), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

/// `SQLSetCursorNameW` through the real DLL: the wide boundary over the same
/// host-local name/state rules. The 128-unit maximum counts `SQLWCHAR` units
/// (not bytes or code points), an explicit `NameLength` selects a unit prefix,
/// duplicate comparison matches the UTF-16 sequence (bare names ASCII
/// case-insensitive), and the empty/state/null/length/handle rules mirror the
/// ANSI form.
#[test]
fn set_cursor_name_w_through_the_dll() {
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
    let close_cursor: Symbol<'_, CloseCursorFn> =
        unsafe { library.get(b"SQLCloseCursor\0") }.expect("SQLCloseCursor");
    let set_cursor_name: Symbol<'_, SetCursorNameWFn> =
        unsafe { library.get(b"SQLSetCursorNameW\0") }.expect("SQLSetCursorNameW");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut stmt2: SqlHandle = std::ptr::null_mut();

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
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt2), SQL_SUCCESS);

        // An allocated statement accepts a wide name, and a rename replaces it.
        assert_eq!(
            set_name_w(*set_cursor_name, stmt, &mut wide("w_first"), -3),
            SQL_SUCCESS
        );
        assert_eq!(
            set_name_w(*set_cursor_name, stmt, &mut wide("w_second"), -3),
            SQL_SUCCESS
        );

        // A duplicate on another statement is 3C000, bare names compare ASCII
        // case-insensitively over the wide sequence, and a distinct name
        // succeeds.
        assert_eq!(
            set_name_w(*set_cursor_name, stmt2, &mut wide("w_second"), -3),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt2),
            *b"3C000"
        );
        assert_eq!(
            set_name_w(*set_cursor_name, stmt2, &mut wide("W_SECOND"), -3),
            SQL_ERROR
        );
        assert_eq!(
            set_name_w(*set_cursor_name, stmt2, &mut wide("w_other"), -3),
            SQL_SUCCESS
        );

        // Reserved prefixes are 34000 and leave the previous name in place.
        for invalid in ["SQLCURwprobe", "sql_curwprobe"] {
            assert_eq!(
                set_name_w(*set_cursor_name, stmt, &mut wide(invalid), -3),
                SQL_ERROR
            );
            assert_eq!(
                diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
                *b"34000"
            );
        }
        assert_eq!(
            set_name_w(*set_cursor_name, stmt2, &mut wide("w_second"), -3),
            SQL_ERROR
        );

        // An explicit NameLength counts SQLWCHAR units: 1 over "é_prefix"
        // stores "é", so stmt2's "é" is a duplicate.
        assert_eq!(
            set_name_w(*set_cursor_name, stmt, &mut wide("é_prefix"), 1),
            SQL_SUCCESS
        );
        assert_eq!(
            set_name_w(*set_cursor_name, stmt2, &mut wide("é"), -3),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt2),
            *b"3C000"
        );

        // An empty name is 34000; a null pointer is HY009; a negative length
        // other than SQL_NTS is HY090.
        assert_eq!(
            set_name_w(*set_cursor_name, stmt, &mut wide(""), 0),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"34000"
        );
        assert_eq!(set_cursor_name(stmt, std::ptr::null_mut(), -3), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY009"
        );
        assert_eq!(
            set_name_w(*set_cursor_name, stmt, &mut wide("w_negative_length"), -4),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );

        // 128 SQLWCHAR units succeed; 129 are 34000 (never truncation).
        assert_eq!(
            set_name_w(*set_cursor_name, stmt, &mut wide(&"c".repeat(128)), -3),
            SQL_SUCCESS
        );
        assert_eq!(
            set_name_w(*set_cursor_name, stmt, &mut wide(&"c".repeat(129)), -3),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"34000"
        );

        // The maximum counts units, not bytes: 128 non-ASCII units succeed.
        assert_eq!(
            set_name_w(*set_cursor_name, stmt, &mut wide(&"é".repeat(128)), -3),
            SQL_SUCCESS
        );
        assert_eq!(
            set_name_w(*set_cursor_name, stmt, &mut wide(&"é".repeat(129)), -3),
            SQL_ERROR
        );

        // The maximum counts units, not code points: 126 ASCII units plus a
        // surrogate pair is 128 units (127 code points) and succeeds, while 127
        // ASCII units plus the pair is 129 units and is 34000.
        let pair_maximum = format!("{}😀", "x".repeat(126));
        assert_eq!(
            set_name_w(*set_cursor_name, stmt, &mut wide(&pair_maximum), -3),
            SQL_SUCCESS
        );
        let pair_too_long = format!("{}😀", "x".repeat(127));
        assert_eq!(
            set_name_w(*set_cursor_name, stmt, &mut wide(&pair_too_long), -3),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"34000"
        );

        // A surrogate-pair name matches itself across statements.
        assert_eq!(
            set_name_w(*set_cursor_name, stmt, &mut wide("dup😀name"), -3),
            SQL_SUCCESS
        );
        assert_eq!(
            set_name_w(*set_cursor_name, stmt2, &mut wide("dup😀name"), -3),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt2),
            *b"3C000"
        );

        // An executed statement is 24000, including after a fetch positions a
        // row; closing the cursor makes it settable again.
        let mut query = b"select customer_id from customers order by customer_id\0".to_vec();
        assert_eq!(exec_direct(stmt2, query.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            set_name_w(*set_cursor_name, stmt2, &mut wide("after_execute"), -3),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt2),
            *b"24000"
        );
        assert_eq!(fetch(stmt2), SQL_SUCCESS);
        assert_eq!(
            set_name_w(*set_cursor_name, stmt2, &mut wide("after_fetch"), -3),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt2),
            *b"24000"
        );
        assert_eq!(close_cursor(stmt2), SQL_SUCCESS);
        assert_eq!(
            set_name_w(*set_cursor_name, stmt2, &mut wide("after_close"), -3),
            SQL_SUCCESS
        );

        // Freeing the statement releases its name for another statement.
        assert_eq!(
            set_name_w(*set_cursor_name, stmt, &mut wide("released_name"), -3),
            SQL_SUCCESS
        );
        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!(
            set_name_w(*set_cursor_name, stmt2, &mut wide("released_name"), -3),
            SQL_SUCCESS
        );

        // A stale handle and a null handle are SQL_INVALID_HANDLE.
        assert_eq!(
            set_name_w(*set_cursor_name, stmt, &mut wide("stale"), -3),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            set_name_w(
                *set_cursor_name,
                std::ptr::null_mut(),
                &mut wide("null"),
                -3
            ),
            SQL_INVALID_HANDLE
        );

        assert_eq!(free(SQL_HANDLE_STMT, stmt2), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

/// `SQLGetCursorName` through the real DLL: a stored name is read back and a
/// rename replaces it; a truncating `BufferLength` (including 0 and 1) copies
/// the prefix and warns `01004`, while an exact fit succeeds; a null
/// `CursorName` writes no text but still reports the length; a fresh statement
/// reports its generated `SQL_CUR` name, stable across calls; a negative
/// `BufferLength` is `HY090`; a null or stale handle is `SQL_INVALID_HANDLE`.
#[test]
fn get_cursor_name_through_the_dll() {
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
    let set_cursor_name: Symbol<'_, SetCursorNameFn> =
        unsafe { library.get(b"SQLSetCursorName\0") }.expect("SQLSetCursorName");
    let get_cursor_name: Symbol<'_, GetCursorNameFn> =
        unsafe { library.get(b"SQLGetCursorName\0") }.expect("SQLGetCursorName");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut stmt2: SqlHandle = std::ptr::null_mut();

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
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt2), SQL_SUCCESS);

        // A stored name is read back with its untruncated character count.
        assert_eq!(
            set_name(
                *set_cursor_name,
                stmt,
                &mut b"read_back_name\0".to_vec(),
                -3
            ),
            SQL_SUCCESS
        );
        let mut buffer = [0u8; 64];
        let mut length: i16 = -1;
        assert_eq!(
            get_name(*get_cursor_name, stmt, &mut buffer, 64, &mut length),
            SQL_SUCCESS
        );
        assert_eq!(&buffer[..14], b"read_back_name");
        assert_eq!(buffer[14], 0);
        assert_eq!(length, 14);

        // BufferLength 4 keeps three characters plus the NUL and warns 01004.
        let mut small = [0xFFu8; 8];
        let mut length: i16 = -1;
        assert_eq!(
            get_name(*get_cursor_name, stmt, &mut small, 4, &mut length),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(&small[..3], b"rea");
        assert_eq!(small[3], 0);
        assert_eq!(length, 14);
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
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(return_code, SQL_SUCCESS_WITH_INFO);

        // BufferLength 1 writes only the NUL; 0 writes nothing; both warn.
        let mut one = [0xFFu8; 8];
        let mut length: i16 = -1;
        assert_eq!(
            get_name(*get_cursor_name, stmt, &mut one, 1, &mut length),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(one[0], 0);
        assert_eq!(length, 14);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"01004"
        );

        let mut zero = [0u8; 8];
        let mut length: i16 = -1;
        assert_eq!(
            get_name(*get_cursor_name, stmt, &mut zero, 0, &mut length),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(zero[..], [0u8; 8]);
        assert_eq!(length, 14);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"01004"
        );

        // BufferLength 15 is the exact fit: the full name plus the NUL.
        let mut exact = [0xFFu8; 16];
        let mut length: i16 = -1;
        assert_eq!(
            get_name(*get_cursor_name, stmt, &mut exact, 15, &mut length),
            SQL_SUCCESS
        );
        assert_eq!(&exact[..14], b"read_back_name");
        assert_eq!(exact[14], 0);
        assert_eq!(length, 14);

        // A null CursorName succeeds, writes no text, and reports the length.
        let mut length: i16 = -1;
        assert_eq!(
            get_cursor_name(stmt, std::ptr::null_mut(), 15, &mut length),
            SQL_SUCCESS
        );
        assert_eq!(length, 14);

        // A rename replaces the stored name.
        assert_eq!(
            set_name(*set_cursor_name, stmt, &mut b"renamed_name\0".to_vec(), -3),
            SQL_SUCCESS
        );
        let mut buffer = [0u8; 64];
        let mut length: i16 = -1;
        assert_eq!(
            get_name(*get_cursor_name, stmt, &mut buffer, 64, &mut length),
            SQL_SUCCESS
        );
        assert_eq!(&buffer[..12], b"renamed_name");
        assert_eq!(buffer[12], 0);
        assert_eq!(length, 12);

        // A fresh statement reports its generated SQL_CUR name, stable across
        // calls and at most 18 characters.
        let mut generated = [0u8; 64];
        let mut generated_length: i16 = -1;
        assert_eq!(
            get_name(
                *get_cursor_name,
                stmt2,
                &mut generated,
                64,
                &mut generated_length
            ),
            SQL_SUCCESS
        );
        assert_eq!(&generated[..7], b"SQL_CUR");
        assert!(generated_length > 0 && generated_length <= 18);
        let mut second = [0u8; 64];
        let mut second_length: i16 = -1;
        assert_eq!(
            get_name(*get_cursor_name, stmt2, &mut second, 64, &mut second_length),
            SQL_SUCCESS
        );
        assert_eq!(second_length, generated_length);
        assert_eq!(
            &second[..generated_length as usize],
            &generated[..generated_length as usize]
        );

        // A negative BufferLength, including SQL_NTS (-3), is HY090.
        let mut negative = [0xFFu8; 8];
        let mut length: i16 = -1;
        assert_eq!(
            get_name(*get_cursor_name, stmt, &mut negative, -1, &mut length),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );
        let mut length: i16 = -1;
        assert_eq!(
            get_name(*get_cursor_name, stmt, &mut negative, -3, &mut length),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );

        // A null handle and a freed statement handle are SQL_INVALID_HANDLE.
        let mut length: i16 = -1;
        assert_eq!(
            get_cursor_name(std::ptr::null_mut(), buffer.as_mut_ptr(), 64, &mut length),
            SQL_INVALID_HANDLE
        );
        assert_eq!(free(SQL_HANDLE_STMT, stmt2), SQL_SUCCESS);
        let mut length: i16 = -1;
        assert_eq!(
            get_name(*get_cursor_name, stmt2, &mut buffer, 64, &mut length),
            SQL_INVALID_HANDLE
        );

        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

/// `SQLGetCursorNameW` through the real DLL: the wide boundary over the same
/// stored name. `BufferLength` and `NameLengthPtr` count `SQLWCHAR` units; a
/// non-ASCII BMP name round-trips and truncates on a unit boundary; a surrogate
/// pair that straddles the boundary is split; `BufferLength` 0 and 1 warn
/// `01004` with the untruncated count; an exact fit succeeds; a null
/// `CursorName` writes no text but still reports the length; a negative
/// `BufferLength` is `HY090`; a null or stale handle is `SQL_INVALID_HANDLE`.
#[test]
fn get_cursor_name_w_through_the_dll() {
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
    let set_cursor_name_w: Symbol<'_, SetCursorNameWFn> =
        unsafe { library.get(b"SQLSetCursorNameW\0") }.expect("SQLSetCursorNameW");
    let get_cursor_name_w: Symbol<'_, GetCursorNameWFn> =
        unsafe { library.get(b"SQLGetCursorNameW\0") }.expect("SQLGetCursorNameW");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut stmt2: SqlHandle = std::ptr::null_mut();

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
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt2), SQL_SUCCESS);

        // A stored name is read back with its untruncated unit count.
        assert_eq!(
            set_name_w(*set_cursor_name_w, stmt, &mut wide("read_back_name"), -3),
            SQL_SUCCESS
        );
        let mut buffer = [0u16; 64];
        let mut length: i16 = -1;
        assert_eq!(
            get_name_w(*get_cursor_name_w, stmt, &mut buffer, 64, &mut length),
            SQL_SUCCESS
        );
        assert_eq!(String::from_utf16_lossy(&buffer[..14]), "read_back_name");
        assert_eq!(buffer[14], 0);
        assert_eq!(length, 14);

        // BufferLength 4 keeps three units plus the NUL and warns 01004.
        let mut small = [0xFFFFu16; 8];
        let mut length: i16 = -1;
        assert_eq!(
            get_name_w(*get_cursor_name_w, stmt, &mut small, 4, &mut length),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(&small[..3], &[b'r' as u16, b'e' as u16, b'a' as u16]);
        assert_eq!(small[3], 0);
        assert_eq!(length, 14);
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
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(return_code, SQL_SUCCESS_WITH_INFO);

        // BufferLength 1 writes only the NUL; 0 writes nothing; both warn.
        let mut one = [0xFFFFu16; 8];
        let mut length: i16 = -1;
        assert_eq!(
            get_name_w(*get_cursor_name_w, stmt, &mut one, 1, &mut length),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(one[0], 0);
        assert_eq!(length, 14);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"01004"
        );

        let mut zero = [0u16; 8];
        let mut length: i16 = -1;
        assert_eq!(
            get_name_w(*get_cursor_name_w, stmt, &mut zero, 0, &mut length),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(zero, [0u16; 8]);
        assert_eq!(length, 14);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"01004"
        );

        // BufferLength 15 is the exact fit: the full name plus the NUL.
        let mut exact = [0xFFFFu16; 16];
        let mut length: i16 = -1;
        assert_eq!(
            get_name_w(*get_cursor_name_w, stmt, &mut exact, 15, &mut length),
            SQL_SUCCESS
        );
        assert_eq!(String::from_utf16_lossy(&exact[..14]), "read_back_name");
        assert_eq!(exact[14], 0);
        assert_eq!(length, 14);

        // A null CursorName succeeds, writes no text, and reports the length.
        let mut length: i16 = -1;
        assert_eq!(
            get_cursor_name_w(stmt, std::ptr::null_mut(), 15, &mut length),
            SQL_SUCCESS
        );
        assert_eq!(length, 14);

        // A 6-unit BMP non-ASCII name round-trips; BufferLength 3 keeps two
        // units plus the NUL, proving the buffer is counted in units.
        assert_eq!(
            set_name_w(*set_cursor_name_w, stmt, &mut wide("é_wïde"), -3),
            SQL_SUCCESS
        );
        let mut non_ascii = [0u16; 8];
        let mut length: i16 = -1;
        assert_eq!(
            get_name_w(*get_cursor_name_w, stmt, &mut non_ascii, 7, &mut length),
            SQL_SUCCESS
        );
        assert_eq!(String::from_utf16_lossy(&non_ascii[..6]), "é_wïde");
        assert_eq!(length, 6);

        let mut short = [0xFFFFu16; 8];
        let mut length: i16 = -1;
        assert_eq!(
            get_name_w(*get_cursor_name_w, stmt, &mut short, 3, &mut length),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(&short[..2], &wide("é_")[..2]);
        assert_eq!(short[2], 0);
        assert_eq!(length, 6);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"01004"
        );

        // A surrogate pair survives an exact-fit read but is split when it
        // straddles the unit boundary: BufferLength 4 keeps "ab" plus the lone
        // high surrogate and warns 01004.
        assert_eq!(
            set_name_w(*set_cursor_name_w, stmt, &mut wide("ab😀cd"), -3),
            SQL_SUCCESS
        );
        let mut pair = [0u16; 8];
        let mut length: i16 = -1;
        assert_eq!(
            get_name_w(*get_cursor_name_w, stmt, &mut pair, 7, &mut length),
            SQL_SUCCESS
        );
        assert_eq!(String::from_utf16_lossy(&pair[..6]), "ab😀cd");
        assert_eq!(length, 6);

        let mut split = [0xFFFFu16; 8];
        let mut length: i16 = -1;
        assert_eq!(
            get_name_w(*get_cursor_name_w, stmt, &mut split, 4, &mut length),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(&split[..3], &[b'a' as u16, b'b' as u16, 0xD83D]);
        assert_eq!(split[3], 0);
        assert_eq!(length, 6);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"01004"
        );

        // A negative BufferLength, including SQL_NTS (-3), is HY090.
        let mut negative = [0xFFFFu16; 8];
        let mut length: i16 = -1;
        assert_eq!(
            get_name_w(*get_cursor_name_w, stmt, &mut negative, -1, &mut length),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );
        let mut length: i16 = -1;
        assert_eq!(
            get_name_w(*get_cursor_name_w, stmt, &mut negative, -3, &mut length),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );

        // A fresh statement reports its generated SQL_CUR name in units.
        let mut generated = [0u16; 64];
        let mut generated_length: i16 = -1;
        assert_eq!(
            get_name_w(
                *get_cursor_name_w,
                stmt2,
                &mut generated,
                64,
                &mut generated_length
            ),
            SQL_SUCCESS
        );
        let generated = String::from_utf16_lossy(&generated[..generated_length as usize]);
        assert!(generated.starts_with("SQL_CUR"));
        assert!(generated_length > 0 && generated_length <= 18);

        // A null handle and a freed statement handle are SQL_INVALID_HANDLE.
        let mut length: i16 = -1;
        assert_eq!(
            get_cursor_name_w(std::ptr::null_mut(), buffer.as_mut_ptr(), 64, &mut length),
            SQL_INVALID_HANDLE
        );
        assert_eq!(free(SQL_HANDLE_STMT, stmt2), SQL_SUCCESS);
        let mut length: i16 = -1;
        assert_eq!(
            get_name_w(*get_cursor_name_w, stmt2, &mut buffer, 64, &mut length),
            SQL_INVALID_HANDLE
        );

        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

/// `SQLNativeSql` through the real DLL: the host-local return is the normalized
/// text (ANSI `SQL_NTS` or an explicit prefix; these inputs are normalizer fixed
/// points), an exact fit
/// succeeds, a shorter buffer copies `BufferLength - 1` bytes plus NUL and
/// warns `01004` with the untruncated length (including `BufferLength` 0), a
/// null `OutStatementText` reports the length and succeeds even with a negative
/// `BufferLength`, and the host owns `08003`, `HY009`, `HY090`, and
/// `SQL_INVALID_HANDLE` for an unconnected/disconnected/freed DBC.
#[test]
fn native_sql_through_the_dll() {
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
    let disconnect: Symbol<'_, DisconnectFn> =
        unsafe { library.get(b"SQLDisconnect\0") }.expect("SQLDisconnect");
    let native_sql: Symbol<'_, NativeSqlFn> =
        unsafe { library.get(b"SQLNativeSql\0") }.expect("SQLNativeSql");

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

        let mut text = b"SELECT 1\0".to_vec();
        let mut out = [0xAAu8; 64];
        let mut length: i32 = -1;

        // An allocated but unconnected connection is 08003.
        assert_eq!(
            native_sql(
                dbc,
                text.as_mut_ptr(),
                -3,
                out.as_mut_ptr(),
                out.len() as i32,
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

        // SQL_NTS returns the NUL-terminated text unchanged.
        let mut passthrough = b"select customer_id from customers\0".to_vec();
        assert_eq!(
            native_sql(
                dbc,
                passthrough.as_mut_ptr(),
                -3,
                out.as_mut_ptr(),
                out.len() as i32,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(&out[..33], b"select customer_id from customers");
        assert_eq!(out[33], 0);
        assert_eq!(length, 33);

        // An explicit TextLength selects exactly that prefix.
        let mut prefixed = b"SELECT 1 -- ignored\0".to_vec();
        assert_eq!(
            native_sql(
                dbc,
                prefixed.as_mut_ptr(),
                8,
                out.as_mut_ptr(),
                out.len() as i32,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(&out[..8], b"SELECT 1");
        assert_eq!(out[8], 0);
        assert_eq!(length, 8);

        // An exact fit (length + 1) succeeds.
        let mut exact = [0xAAu8; 9];
        assert_eq!(
            native_sql(
                dbc,
                text.as_mut_ptr(),
                -3,
                exact.as_mut_ptr(),
                9,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(&exact, b"SELECT 1\0");
        assert_eq!(length, 8);

        // BufferLength 4 keeps three bytes plus NUL, warns 01004, and reports
        // the untruncated length.
        let mut small = [0xAAu8; 8];
        assert_eq!(
            native_sql(
                dbc,
                text.as_mut_ptr(),
                -3,
                small.as_mut_ptr(),
                4,
                &mut length,
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(&small[..3], b"SEL");
        assert_eq!(small[3], 0);
        assert_eq!(length, 8);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"01004"
        );
        let mut return_code: i16 = -1;
        assert_eq!(
            get_diag_field(
                SQL_HANDLE_DBC,
                dbc,
                0,
                SQL_DIAG_RETURNCODE,
                (&mut return_code as *mut i16).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(return_code, SQL_SUCCESS_WITH_INFO);

        // BufferLength 0 writes no bytes and still warns 01004.
        let mut zero = [0xAAu8; 4];
        assert_eq!(
            native_sql(
                dbc,
                text.as_mut_ptr(),
                -3,
                zero.as_mut_ptr(),
                0,
                &mut length,
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(zero, [0xAAu8; 4]);
        assert_eq!(length, 8);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"01004"
        );

        // A null output reports the length and writes no text.
        assert_eq!(
            native_sql(
                dbc,
                text.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                256,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(length, 8);

        // A negative BufferLength with a null output still succeeds.
        assert_eq!(
            native_sql(
                dbc,
                text.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                -1,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(length, 8);

        // A null input is HY009.
        assert_eq!(
            native_sql(
                dbc,
                std::ptr::null_mut(),
                -3,
                out.as_mut_ptr(),
                out.len() as i32,
                &mut length,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"HY009"
        );

        // A negative TextLength other than SQL_NTS is HY090.
        assert_eq!(
            native_sql(
                dbc,
                text.as_mut_ptr(),
                -1,
                out.as_mut_ptr(),
                out.len() as i32,
                &mut length,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"HY090"
        );

        // A negative BufferLength with a non-null output is HY090.
        assert_eq!(
            native_sql(
                dbc,
                text.as_mut_ptr(),
                -3,
                out.as_mut_ptr(),
                -1,
                &mut length,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"HY090"
        );

        // A null DBC is SQL_INVALID_HANDLE.
        assert_eq!(
            native_sql(
                std::ptr::null_mut(),
                text.as_mut_ptr(),
                -3,
                out.as_mut_ptr(),
                out.len() as i32,
                &mut length,
            ),
            SQL_INVALID_HANDLE
        );

        // After SQLDisconnect the DBC is still valid and the call is 08003.
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(
            native_sql(
                dbc,
                text.as_mut_ptr(),
                -3,
                out.as_mut_ptr(),
                out.len() as i32,
                &mut length,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"08003"
        );

        // A freed DBC is SQL_INVALID_HANDLE.
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(
            native_sql(
                dbc,
                text.as_mut_ptr(),
                -3,
                out.as_mut_ptr(),
                out.len() as i32,
                &mut length,
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

/// `SQLNativeSqlW` through the real DLL: the host-local return is the normalized
/// text counted in `SQLWCHAR` units (`SQL_NTS` or an explicit unit prefix; these
/// inputs are normalizer fixed points), succeeds on an exact fit, copies `BufferLength - 1` units plus
/// NUL and warns `01004` with the untruncated unit count when the text does not
/// fit (including `BufferLength` 0 and a split surrogate pair), reports the
/// length for a null output even with a negative `BufferLength`, and owns
/// `08003`, `HY009`, `HY090`, and `SQL_INVALID_HANDLE`.
#[test]
fn native_sql_w_through_the_dll() {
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
    let disconnect: Symbol<'_, DisconnectFn> =
        unsafe { library.get(b"SQLDisconnect\0") }.expect("SQLDisconnect");
    let native_sql_w: Symbol<'_, NativeSqlWFn> =
        unsafe { library.get(b"SQLNativeSqlW\0") }.expect("SQLNativeSqlW");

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

        let mut text = wide("SELECT 1");
        let mut out = [0xAAAAu16; 64];
        let mut length: i32 = -1;
        let select_one: Vec<u16> = "SELECT 1".encode_utf16().collect();

        // An allocated but unconnected connection is 08003.
        assert_eq!(
            native_sql_w(
                dbc,
                text.as_mut_ptr(),
                -3,
                out.as_mut_ptr(),
                out.len() as i32,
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

        // SQL_NTS returns the NUL-terminated text unchanged, in units.
        assert_eq!(
            native_sql_w(
                dbc,
                text.as_mut_ptr(),
                -3,
                out.as_mut_ptr(),
                out.len() as i32,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(&out[..8], select_one.as_slice());
        assert_eq!(out[8], 0);
        assert_eq!(length, 8);

        // An explicit TextLength selects exactly that unit prefix.
        let mut prefixed = wide("SELECT 1 -- ignored");
        assert_eq!(
            native_sql_w(
                dbc,
                prefixed.as_mut_ptr(),
                8,
                out.as_mut_ptr(),
                out.len() as i32,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(&out[..8], select_one.as_slice());
        assert_eq!(out[8], 0);
        assert_eq!(length, 8);

        // TextLength 10 selects ten units, including a whole surrogate pair.
        let mut non_bmp = wide("SELECT '😀'");
        let non_bmp_units: Vec<u16> = "SELECT '😀'".encode_utf16().collect();
        assert_eq!(
            native_sql_w(
                dbc,
                non_bmp.as_mut_ptr(),
                10,
                out.as_mut_ptr(),
                out.len() as i32,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(&out[..10], &non_bmp_units[..10]);
        assert_eq!(out[10], 0);
        assert_eq!(length, 10);

        // An exact fit (units + 1) succeeds.
        let mut exact = [0xAAAAu16; 9];
        assert_eq!(
            native_sql_w(
                dbc,
                text.as_mut_ptr(),
                -3,
                exact.as_mut_ptr(),
                9,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(&exact[..8], select_one.as_slice());
        assert_eq!(exact[8], 0);
        assert_eq!(length, 8);

        // BufferLength 4 keeps three units plus NUL, warns 01004, and reports
        // the untruncated unit count.
        let mut small = [0xAAAAu16; 8];
        assert_eq!(
            native_sql_w(
                dbc,
                text.as_mut_ptr(),
                -3,
                small.as_mut_ptr(),
                4,
                &mut length,
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(&small[..3], &select_one[..3]);
        assert_eq!(small[3], 0);
        assert_eq!(length, 8);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"01004"
        );
        let mut return_code: i16 = -1;
        assert_eq!(
            get_diag_field(
                SQL_HANDLE_DBC,
                dbc,
                0,
                SQL_DIAG_RETURNCODE,
                (&mut return_code as *mut i16).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(return_code, SQL_SUCCESS_WITH_INFO);

        // BufferLength 0 writes no units and still warns 01004.
        let mut zero = [0xAAAAu16; 4];
        assert_eq!(
            native_sql_w(
                dbc,
                text.as_mut_ptr(),
                -3,
                zero.as_mut_ptr(),
                0,
                &mut length,
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(zero, [0xAAAAu16; 4]);
        assert_eq!(length, 8);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"01004"
        );

        // A null output reports the length and writes no text.
        assert_eq!(
            native_sql_w(
                dbc,
                text.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                256,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(length, 8);

        // A negative BufferLength with a null output still succeeds.
        assert_eq!(
            native_sql_w(
                dbc,
                text.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                -1,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(length, 8);

        // The non-BMP round trip reports 11 units, not 22 bytes.
        let mut wide_out = [0xAAAAu16; 12];
        assert_eq!(
            native_sql_w(
                dbc,
                non_bmp.as_mut_ptr(),
                -3,
                wide_out.as_mut_ptr(),
                12,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(&wide_out[..11], non_bmp_units.as_slice());
        assert_eq!(wide_out[11], 0);
        assert_eq!(length, 11);

        // BufferLength 10 splits the pair: nine units end in the lone high
        // surrogate, and the untruncated unit count is 11.
        let mut split = [0xAAAAu16; 12];
        assert_eq!(
            native_sql_w(
                dbc,
                non_bmp.as_mut_ptr(),
                -3,
                split.as_mut_ptr(),
                10,
                &mut length,
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(&split[..8], &non_bmp_units[..8]);
        assert_eq!(split[8], 0xD83D);
        assert_eq!(split[9], 0);
        assert_eq!(length, 11);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"01004"
        );

        // A null input is HY009.
        assert_eq!(
            native_sql_w(
                dbc,
                std::ptr::null_mut(),
                -3,
                out.as_mut_ptr(),
                out.len() as i32,
                &mut length,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"HY009"
        );

        // A negative TextLength other than SQL_NTS is HY090.
        assert_eq!(
            native_sql_w(
                dbc,
                text.as_mut_ptr(),
                -1,
                out.as_mut_ptr(),
                out.len() as i32,
                &mut length,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"HY090"
        );

        // A negative BufferLength with a non-null output is HY090.
        assert_eq!(
            native_sql_w(
                dbc,
                text.as_mut_ptr(),
                -3,
                out.as_mut_ptr(),
                -1,
                &mut length,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"HY090"
        );

        // A null DBC is SQL_INVALID_HANDLE.
        assert_eq!(
            native_sql_w(
                std::ptr::null_mut(),
                text.as_mut_ptr(),
                -3,
                out.as_mut_ptr(),
                out.len() as i32,
                &mut length,
            ),
            SQL_INVALID_HANDLE
        );

        // After SQLDisconnect the DBC is still valid and the call is 08003.
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(
            native_sql_w(
                dbc,
                text.as_mut_ptr(),
                -3,
                out.as_mut_ptr(),
                out.len() as i32,
                &mut length,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"08003"
        );

        // A freed DBC is SQL_INVALID_HANDLE.
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(
            native_sql_w(
                dbc,
                text.as_mut_ptr(),
                -3,
                out.as_mut_ptr(),
                out.len() as i32,
                &mut length,
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

/// `SQL_ATTR_ROW_ARRAY_SIZE` reads and writes `SQLULEN`; a value in
/// `1..=65535` is honored, and 0, null, a negative native value, or a value
/// above the host cap is `HY024`.
#[test]
fn set_stmt_attr_row_array_size_through_the_dll() {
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
        let disconnect: Symbol<'_, DisconnectFn> =
            unsafe { library.get(b"SQLDisconnect\0") }.expect("SQLDisconnect");
        let prepare: Symbol<'_, PrepareFn> =
            unsafe { library.get(b"SQLPrepare\0") }.expect("SQLPrepare");
        let execute: Symbol<'_, ExecuteFn> =
            unsafe { library.get(b"SQLExecute\0") }.expect("SQLExecute");
        let set_stmt_attr: Symbol<'_, SetAttrFn> =
            unsafe { library.get(b"SQLSetStmtAttr\0") }.expect("SQLSetStmtAttr");
        let get_stmt_attr: Symbol<'_, GetAttrFn> =
            unsafe { library.get(b"SQLGetStmtAttr\0") }.expect("SQLGetStmtAttr");
        let get_diag_rec: Symbol<'_, GetDiagRecFn> =
            unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");

        let mut env: SqlHandle = std::ptr::null_mut();
        let mut dbc: SqlHandle = std::ptr::null_mut();
        let mut stmt: SqlHandle = std::ptr::null_mut();
        // SAFETY: the driver owns whatever it allocates and the handles are
        // freed below.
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
        }

        let get = |stmt: SqlHandle| get_stmt_ulen(*get_stmt_attr, stmt, SQL_ATTR_ROW_ARRAY_SIZE);
        assert_eq!(get(stmt), (SQL_SUCCESS, 1));

        // SAFETY: the statement is live and integer attributes are passed by
        // value in ValuePtr.
        unsafe {
            assert_eq!(
                set_stmt_attr(stmt, SQL_ATTR_ROW_ARRAY_SIZE, 4usize as *mut c_void, 0),
                SQL_SUCCESS
            );
            assert_eq!(get(stmt), (SQL_SUCCESS, 4));
            assert_eq!(
                set_stmt_attr(stmt, SQL_ATTR_ROW_ARRAY_SIZE, 1000usize as *mut c_void, 0),
                SQL_SUCCESS
            );
            assert_eq!(get(stmt), (SQL_SUCCESS, 1000));

            // 0, a null ValuePtr, and -1 are HY024 and leave the value alone.
            // 0 and a null ValuePtr are the same null address, and -1 is a
            // negative native value: all are HY024 and leave the value alone.
            for invalid in [std::ptr::null_mut(), (-1isize) as *mut c_void] {
                assert_eq!(
                    set_stmt_attr(stmt, SQL_ATTR_ROW_ARRAY_SIZE, invalid, 0),
                    SQL_ERROR
                );
                assert_eq!(
                    diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
                    *b"HY024"
                );
                assert_eq!(get(stmt), (SQL_SUCCESS, 1000));
            }

            // The host caps the rowset size at 65535 so the per-fetch row
            // status array stays bounded; 65536 is HY024 and leaves the value
            // alone.
            assert_eq!(
                set_stmt_attr(stmt, SQL_ATTR_ROW_ARRAY_SIZE, 65535usize as *mut c_void, 0),
                SQL_SUCCESS
            );
            assert_eq!(get(stmt), (SQL_SUCCESS, 65535));
            assert_eq!(
                set_stmt_attr(stmt, SQL_ATTR_ROW_ARRAY_SIZE, 65536usize as *mut c_void, 0),
                SQL_ERROR
            );
            assert_eq!(
                diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
                *b"HY024"
            );
            assert_eq!(get(stmt), (SQL_SUCCESS, 65535));

            // No prepared or open-cursor gate.
            let mut query = b"select name from customers order by customer_id\0".to_vec();
            assert_eq!(prepare(stmt, query.as_mut_ptr(), -3), SQL_SUCCESS);
            assert_eq!(
                set_stmt_attr(stmt, SQL_ATTR_ROW_ARRAY_SIZE, 4usize as *mut c_void, 0),
                SQL_SUCCESS
            );
            assert_eq!(execute(stmt), SQL_SUCCESS);
            assert_eq!(
                set_stmt_attr(stmt, SQL_ATTR_ROW_ARRAY_SIZE, 5usize as *mut c_void, 0),
                SQL_SUCCESS
            );
            assert_eq!(get(stmt), (SQL_SUCCESS, 5));

            // A null output pointer writes nothing and succeeds.
            let mut length: i32 = 0;
            assert_eq!(
                get_stmt_attr(
                    stmt,
                    SQL_ATTR_ROW_ARRAY_SIZE,
                    std::ptr::null_mut(),
                    0,
                    &mut length,
                ),
                SQL_SUCCESS
            );

            // A null statement handle is SQL_INVALID_HANDLE for set and get.
            assert_eq!(
                set_stmt_attr(
                    std::ptr::null_mut(),
                    SQL_ATTR_ROW_ARRAY_SIZE,
                    4usize as *mut c_void,
                    0
                ),
                SQL_INVALID_HANDLE
            );
            assert_eq!(get(std::ptr::null_mut()).0, SQL_INVALID_HANDLE);

            // A freed statement is SQL_INVALID_HANDLE for set and get.
            let mut freed: SqlHandle = std::ptr::null_mut();
            assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut freed), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_STMT, freed), SQL_SUCCESS);
            assert_eq!(
                set_stmt_attr(freed, SQL_ATTR_ROW_ARRAY_SIZE, 4usize as *mut c_void, 0),
                SQL_INVALID_HANDLE
            );
            assert_eq!(get(freed).0, SQL_INVALID_HANDLE);

            // A disconnected connection invalidates its live statement handle.
            assert_eq!(disconnect(dbc), SQL_SUCCESS);
            assert_eq!(
                set_stmt_attr(stmt, SQL_ATTR_ROW_ARRAY_SIZE, 4usize as *mut c_void, 0),
                SQL_INVALID_HANDLE
            );
            assert_eq!(get(stmt).0, SQL_INVALID_HANDLE);

            assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_INVALID_HANDLE);
            assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
        }
    });
}

/// `SQL_ATTR_ROW_STATUS_PTR` and `SQL_ATTR_ROWS_FETCHED_PTR` store any pointer,
/// including null, and are read back at `SQLPOINTER` width without a
/// dereference.
#[test]
fn set_stmt_attr_row_status_and_rows_fetched_ptr_through_the_dll() {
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
        let disconnect: Symbol<'_, DisconnectFn> =
            unsafe { library.get(b"SQLDisconnect\0") }.expect("SQLDisconnect");
        let prepare: Symbol<'_, PrepareFn> =
            unsafe { library.get(b"SQLPrepare\0") }.expect("SQLPrepare");
        let execute: Symbol<'_, ExecuteFn> =
            unsafe { library.get(b"SQLExecute\0") }.expect("SQLExecute");
        let set_stmt_attr: Symbol<'_, SetAttrFn> =
            unsafe { library.get(b"SQLSetStmtAttr\0") }.expect("SQLSetStmtAttr");
        let get_stmt_attr: Symbol<'_, GetAttrFn> =
            unsafe { library.get(b"SQLGetStmtAttr\0") }.expect("SQLGetStmtAttr");

        let mut env: SqlHandle = std::ptr::null_mut();
        let mut dbc: SqlHandle = std::ptr::null_mut();
        let mut stmt: SqlHandle = std::ptr::null_mut();
        // SAFETY: the driver owns whatever it allocates and the handles are
        // freed below.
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
        }

        for attribute in [SQL_ATTR_ROW_STATUS_PTR, SQL_ATTR_ROWS_FETCHED_PTR] {
            assert_eq!(
                get_stmt_pointer(*get_stmt_attr, stmt, attribute),
                (SQL_SUCCESS, std::ptr::null_mut())
            );
        }

        let mut status_cell = [0u16; 3];
        let status_pointer = status_cell.as_mut_ptr().cast::<c_void>();
        let mut fetched_cell: usize = 0;
        let fetched_pointer = std::ptr::addr_of_mut!(fetched_cell).cast::<c_void>();
        // SAFETY: the statement is live and the pointer values are stored, not
        // dereferenced, by set/get.
        unsafe {
            assert_eq!(
                set_stmt_attr(stmt, SQL_ATTR_ROW_STATUS_PTR, status_pointer, 0),
                SQL_SUCCESS
            );
            assert_eq!(
                get_stmt_pointer(*get_stmt_attr, stmt, SQL_ATTR_ROW_STATUS_PTR),
                (SQL_SUCCESS, status_pointer)
            );
            assert_eq!(
                set_stmt_attr(stmt, SQL_ATTR_ROWS_FETCHED_PTR, fetched_pointer, 0),
                SQL_SUCCESS
            );
            assert_eq!(
                get_stmt_pointer(*get_stmt_attr, stmt, SQL_ATTR_ROWS_FETCHED_PTR),
                (SQL_SUCCESS, fetched_pointer)
            );

            // An arbitrary non-null pointer round-trips without a dereference.
            let arbitrary = std::ptr::dangling_mut::<c_void>();
            assert_eq!(
                set_stmt_attr(stmt, SQL_ATTR_ROW_STATUS_PTR, arbitrary, 0),
                SQL_SUCCESS
            );
            assert_eq!(
                get_stmt_pointer(*get_stmt_attr, stmt, SQL_ATTR_ROW_STATUS_PTR),
                (SQL_SUCCESS, arbitrary)
            );

            // A null pointer clears each attribute.
            for attribute in [SQL_ATTR_ROW_STATUS_PTR, SQL_ATTR_ROWS_FETCHED_PTR] {
                assert_eq!(
                    set_stmt_attr(stmt, attribute, std::ptr::null_mut(), 0),
                    SQL_SUCCESS
                );
                assert_eq!(
                    get_stmt_pointer(*get_stmt_attr, stmt, attribute),
                    (SQL_SUCCESS, std::ptr::null_mut())
                );
            }

            // No prepared or open-cursor gate.
            let mut query = b"select name from customers order by customer_id\0".to_vec();
            assert_eq!(prepare(stmt, query.as_mut_ptr(), -3), SQL_SUCCESS);
            assert_eq!(
                set_stmt_attr(stmt, SQL_ATTR_ROW_STATUS_PTR, status_pointer, 0),
                SQL_SUCCESS
            );
            assert_eq!(execute(stmt), SQL_SUCCESS);
            assert_eq!(
                set_stmt_attr(stmt, SQL_ATTR_ROWS_FETCHED_PTR, fetched_pointer, 0),
                SQL_SUCCESS
            );

            // A null output pointer writes nothing and succeeds.
            let mut length: i32 = 0;
            for attribute in [SQL_ATTR_ROW_STATUS_PTR, SQL_ATTR_ROWS_FETCHED_PTR] {
                assert_eq!(
                    get_stmt_attr(stmt, attribute, std::ptr::null_mut(), 0, &mut length),
                    SQL_SUCCESS
                );
            }

            // A null statement handle is SQL_INVALID_HANDLE for set and get.
            for attribute in [SQL_ATTR_ROW_STATUS_PTR, SQL_ATTR_ROWS_FETCHED_PTR] {
                assert_eq!(
                    set_stmt_attr(std::ptr::null_mut(), attribute, std::ptr::null_mut(), 0),
                    SQL_INVALID_HANDLE
                );
                assert_eq!(
                    get_stmt_pointer(*get_stmt_attr, std::ptr::null_mut(), attribute).0,
                    SQL_INVALID_HANDLE
                );
            }

            let mut freed: SqlHandle = std::ptr::null_mut();
            assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut freed), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_STMT, freed), SQL_SUCCESS);
            for attribute in [SQL_ATTR_ROW_STATUS_PTR, SQL_ATTR_ROWS_FETCHED_PTR] {
                assert_eq!(
                    set_stmt_attr(freed, attribute, std::ptr::null_mut(), 0),
                    SQL_INVALID_HANDLE
                );
                assert_eq!(
                    get_stmt_pointer(*get_stmt_attr, freed, attribute).0,
                    SQL_INVALID_HANDLE
                );
            }

            assert_eq!(disconnect(dbc), SQL_SUCCESS);
            for attribute in [SQL_ATTR_ROW_STATUS_PTR, SQL_ATTR_ROWS_FETCHED_PTR] {
                assert_eq!(
                    set_stmt_attr(stmt, attribute, std::ptr::null_mut(), 0),
                    SQL_INVALID_HANDLE
                );
                assert_eq!(
                    get_stmt_pointer(*get_stmt_attr, stmt, attribute).0,
                    SQL_INVALID_HANDLE
                );
            }

            assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_INVALID_HANDLE);
            assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
        }
    });
}

/// `SQLFetchScroll` through the DLL: a static cursor fetches a bound rowset in
/// each orientation (`FIRST`, `ABSOLUTE`, `LAST`, and the no-data edges), with
/// the row status and rows-fetched buffers written.
#[test]
fn fetch_scroll_through_the_dll() {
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
        let fetch_scroll: Symbol<'_, FetchScrollFn> =
            unsafe { library.get(b"SQLFetchScroll\0") }.expect("SQLFetchScroll");
        let bind_col: Symbol<'_, BindColFn> =
            unsafe { library.get(b"SQLBindCol\0") }.expect("SQLBindCol");
        let set_stmt_attr: Symbol<'_, SetAttrFn> =
            unsafe { library.get(b"SQLSetStmtAttr\0") }.expect("SQLSetStmtAttr");
        let close_cursor: Symbol<'_, CloseCursorFn> =
            unsafe { library.get(b"SQLCloseCursor\0") }.expect("SQLCloseCursor");
        let get_diag_rec: Symbol<'_, GetDiagRecFn> =
            unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");

        let mut env: SqlHandle = std::ptr::null_mut();
        let mut dbc: SqlHandle = std::ptr::null_mut();
        let mut stmt: SqlHandle = std::ptr::null_mut();
        let mut statuses = [0xFFFFu16; 2];
        let mut fetched: usize = 99;
        let mut data = [0u8; 64];
        let mut indicators = [-1isize; 2];

        // SAFETY: the driver owns whatever it allocates; every buffer is sized
        // for the call and the handles are freed below.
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
                    0
                ),
                SQL_SUCCESS
            );
            assert_eq!(
                set_stmt_attr(stmt, SQL_ATTR_ROW_ARRAY_SIZE, 2usize as *mut c_void, 0),
                SQL_SUCCESS
            );
            assert_eq!(
                set_stmt_attr(
                    stmt,
                    SQL_ATTR_ROW_STATUS_PTR,
                    statuses.as_mut_ptr().cast(),
                    0
                ),
                SQL_SUCCESS
            );
            assert_eq!(
                set_stmt_attr(
                    stmt,
                    SQL_ATTR_ROWS_FETCHED_PTR,
                    std::ptr::addr_of_mut!(fetched).cast(),
                    0
                ),
                SQL_SUCCESS
            );
            assert_eq!(
                bind_col(
                    stmt,
                    1,
                    SQL_C_CHAR,
                    data.as_mut_ptr().cast(),
                    32,
                    indicators.as_mut_ptr(),
                ),
                SQL_SUCCESS
            );
            let mut query = b"select customer_id from customers order by customer_id\0".to_vec();
            assert_eq!(exec_direct(stmt, query.as_mut_ptr(), -3), SQL_SUCCESS);

            // LAST over the six-row result with a two-row rowset starts at
            // row 5; the first bound row is 5 and both statuses are success.
            assert_eq!(fetch_scroll(stmt, SQL_FETCH_LAST, 0), SQL_SUCCESS);
            assert_eq!(fetched, 2);
            assert_eq!(statuses, [SQL_ROW_SUCCESS, SQL_ROW_SUCCESS]);
            assert_eq!(indicators[0], 1);
            assert_eq!(&data[..2], b"5\0");

            // FIRST returns row 1, and PRIOR at the first row is SQL_NO_DATA
            // with the rows-fetched buffer reset to 0.
            assert_eq!(fetch_scroll(stmt, SQL_FETCH_FIRST, 0), SQL_SUCCESS);
            assert_eq!(&data[..2], b"1\0");
            assert_eq!(fetch_scroll(stmt, SQL_FETCH_PRIOR, 0), SQL_NO_DATA);
            assert_eq!(fetched, 0);

            // A forward-only cursor rejects a non-NEXT orientation as HY106.
            assert_eq!(close_cursor(stmt), SQL_SUCCESS);
            assert_eq!(
                set_stmt_attr(
                    stmt,
                    SQL_ATTR_CURSOR_TYPE,
                    SQL_CURSOR_FORWARD_ONLY as *mut c_void,
                    0
                ),
                SQL_SUCCESS
            );
            assert_eq!(exec_direct(stmt, query.as_mut_ptr(), -3), SQL_SUCCESS);
            assert_eq!(fetch_scroll(stmt, SQL_FETCH_NEXT, 0), SQL_SUCCESS);
            assert_eq!(fetch_scroll(stmt, SQL_FETCH_PRIOR, 0), SQL_ERROR);
            assert_eq!(
                diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
                *b"HY106"
            );

            assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
        }
    });
}

#[test]
fn extended_fetch_through_the_dll() {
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
        let extended_fetch: Symbol<'_, ExtendedFetchFn> =
            unsafe { library.get(b"SQLExtendedFetch\0") }.expect("SQLExtendedFetch");
        let fetch: Symbol<'_, FetchFn> = unsafe { library.get(b"SQLFetch\0") }.expect("SQLFetch");
        let bind_col: Symbol<'_, BindColFn> =
            unsafe { library.get(b"SQLBindCol\0") }.expect("SQLBindCol");
        let set_stmt_attr: Symbol<'_, SetAttrFn> =
            unsafe { library.get(b"SQLSetStmtAttr\0") }.expect("SQLSetStmtAttr");
        let get_diag_rec: Symbol<'_, GetDiagRecFn> =
            unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");

        let mut env: SqlHandle = std::ptr::null_mut();
        let mut dbc: SqlHandle = std::ptr::null_mut();
        let mut stmt: SqlHandle = std::ptr::null_mut();
        let mut statuses = [0xFFFFu16; 2];
        let mut stmt_statuses = [0xFFFFu16; 2];
        let mut fetched: usize = 99;
        let mut row_count: usize = 99;
        let mut data = [0u8; 64];
        let mut indicators = [-1isize; 2];

        // SAFETY: the driver owns whatever it allocates; every buffer is sized
        // for the call and the handles are freed below.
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
                    0
                ),
                SQL_SUCCESS
            );
            // The ODBC 2.x `SQL_ROWSET_SIZE` aliases the 3.x row-array-size
            // header (ADR 0010 decision 7).
            assert_eq!(
                set_stmt_attr(stmt, SQL_ROWSET_SIZE, 2usize as *mut c_void, 0),
                SQL_SUCCESS
            );
            assert_eq!(
                set_stmt_attr(
                    stmt,
                    SQL_ATTR_ROW_STATUS_PTR,
                    stmt_statuses.as_mut_ptr().cast(),
                    0
                ),
                SQL_SUCCESS
            );
            assert_eq!(
                set_stmt_attr(
                    stmt,
                    SQL_ATTR_ROWS_FETCHED_PTR,
                    std::ptr::addr_of_mut!(fetched).cast(),
                    0
                ),
                SQL_SUCCESS
            );
            assert_eq!(
                bind_col(
                    stmt,
                    1,
                    SQL_C_CHAR,
                    data.as_mut_ptr().cast(),
                    32,
                    indicators.as_mut_ptr(),
                ),
                SQL_SUCCESS
            );
            let mut query = b"select customer_id from customers order by customer_id\0".to_vec();
            assert_eq!(exec_direct(stmt, query.as_mut_ptr(), -3), SQL_SUCCESS);

            // The 2.x call writes its own row-count and status buffers and
            // leaves the statement's row-status and rows-fetched attributes
            // untouched.
            assert_eq!(
                extended_fetch(
                    stmt,
                    SQL_FETCH_NEXT as u16,
                    0,
                    &mut row_count,
                    statuses.as_mut_ptr(),
                ),
                SQL_SUCCESS
            );
            assert_eq!(row_count, 2);
            assert_eq!(statuses, [SQL_ROW_SUCCESS, SQL_ROW_SUCCESS]);
            assert_eq!(fetched, 99);
            assert_eq!(stmt_statuses, [0xFFFF, 0xFFFF]);
            assert_eq!(&data[..2], b"1\0");

            // Mixing with SQLFetch on the same cursor is HY010.
            assert_eq!(fetch(stmt), SQL_ERROR);
            assert_eq!(
                diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
                *b"HY010"
            );

            assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
        }
    });
}

#[test]
fn fetch_block_rowset_through_the_dll() {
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
        let disconnect: Symbol<'_, DisconnectFn> =
            unsafe { library.get(b"SQLDisconnect\0") }.expect("SQLDisconnect");
        let exec_direct: Symbol<'_, ExecDirectFn> =
            unsafe { library.get(b"SQLExecDirect\0") }.expect("SQLExecDirect");
        let fetch: Symbol<'_, FetchFn> = unsafe { library.get(b"SQLFetch\0") }.expect("SQLFetch");
        let bind_col: Symbol<'_, BindColFn> =
            unsafe { library.get(b"SQLBindCol\0") }.expect("SQLBindCol");
        let close_cursor: Symbol<'_, CloseCursorFn> =
            unsafe { library.get(b"SQLCloseCursor\0") }.expect("SQLCloseCursor");
        let set_stmt_attr: Symbol<'_, SetAttrFn> =
            unsafe { library.get(b"SQLSetStmtAttr\0") }.expect("SQLSetStmtAttr");

        let mut env: SqlHandle = std::ptr::null_mut();
        let mut dbc: SqlHandle = std::ptr::null_mut();
        let mut stmt: SqlHandle = std::ptr::null_mut();
        // SAFETY: the driver owns whatever it allocates and the handles are
        // freed below.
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
        }

        let mut query = b"select name from customers order by customer_id\0".to_vec();
        let mut statuses = [0xFFFFu16; 3];
        let status_pointer = statuses.as_mut_ptr().cast::<c_void>();
        let mut fetched: usize = 99;
        let fetched_pointer = std::ptr::addr_of_mut!(fetched).cast::<c_void>();

        // --- Column-wise: data stride is BufferLength, indicator stride 8 ---
        // SAFETY: the statement is live and every buffer is sized for its use.
        unsafe {
            assert_eq!(exec_direct(stmt, query.as_mut_ptr(), -3), SQL_SUCCESS);
            assert_eq!(
                set_stmt_attr(stmt, SQL_ATTR_ROW_ARRAY_SIZE, 3usize as *mut c_void, 0),
                SQL_SUCCESS
            );
            assert_eq!(
                set_stmt_attr(stmt, SQL_ATTR_ROW_STATUS_PTR, status_pointer, 0),
                SQL_SUCCESS
            );
            assert_eq!(
                set_stmt_attr(stmt, SQL_ATTR_ROWS_FETCHED_PTR, fetched_pointer, 0),
                SQL_SUCCESS
            );
            // A column-wise binding ignores the offset cell.
            let mut offset: isize = 8;
            assert_eq!(
                set_stmt_attr(
                    stmt,
                    SQL_ATTR_ROW_BIND_OFFSET_PTR,
                    std::ptr::addr_of_mut!(offset).cast(),
                    0
                ),
                SQL_SUCCESS
            );
            let mut data = [0xFFu8; 48];
            let mut indicators = [7isize; 3];
            assert_eq!(
                bind_col(
                    stmt,
                    1,
                    SQL_C_CHAR,
                    data.as_mut_ptr().cast(),
                    16,
                    indicators.as_mut_ptr(),
                ),
                SQL_SUCCESS
            );
            statuses = [0xFFFF; 3];
            fetched = 99;
            assert_eq!(fetch(stmt), SQL_SUCCESS);
            assert_eq!(fetched, 3);
            assert_eq!(statuses, [SQL_ROW_SUCCESS; 3]);
            assert_eq!(&data[..6], b"Alice\0");
            assert_eq!(&data[16..20], b"Bob\0");
            assert_eq!(&data[32..38], b"Carol\0");
            assert_eq!(indicators, [5, 3, 5]);

            // --- Row-wise: data and indicator stride are the bind type ---
            assert_eq!(close_cursor(stmt), SQL_SUCCESS);
            assert_eq!(exec_direct(stmt, query.as_mut_ptr(), -3), SQL_SUCCESS);
            assert_eq!(
                set_stmt_attr(stmt, SQL_ATTR_ROW_ARRAY_SIZE, 3usize as *mut c_void, 0),
                SQL_SUCCESS
            );
            assert_eq!(
                set_stmt_attr(stmt, SQL_ATTR_ROW_BIND_TYPE, 32usize as *mut c_void, 0),
                SQL_SUCCESS
            );
            assert_eq!(
                set_stmt_attr(stmt, SQL_ATTR_ROW_BIND_OFFSET_PTR, std::ptr::null_mut(), 0),
                SQL_SUCCESS
            );
            let mut data = [0xFFu8; 128];
            let mut indicators = [7isize; 12];
            assert_eq!(
                bind_col(
                    stmt,
                    1,
                    SQL_C_CHAR,
                    data.as_mut_ptr().add(8).cast(),
                    16,
                    indicators.as_mut_ptr().add(1),
                ),
                SQL_SUCCESS
            );
            statuses = [0xFFFF; 3];
            fetched = 99;
            assert_eq!(fetch(stmt), SQL_SUCCESS);
            assert_eq!(fetched, 3);
            assert_eq!(statuses, [SQL_ROW_SUCCESS; 3]);
            assert_eq!(&data[8..14], b"Alice\0");
            assert_eq!(&data[40..44], b"Bob\0");
            assert_eq!(&data[72..78], b"Carol\0");
            assert_eq!([indicators[1], indicators[5], indicators[9]], [5, 3, 5]);

            // --- Row-wise offset: bound + offset + index * bind type ---
            assert_eq!(close_cursor(stmt), SQL_SUCCESS);
            assert_eq!(exec_direct(stmt, query.as_mut_ptr(), -3), SQL_SUCCESS);
            assert_eq!(
                set_stmt_attr(stmt, SQL_ATTR_ROW_ARRAY_SIZE, 3usize as *mut c_void, 0),
                SQL_SUCCESS
            );
            assert_eq!(
                set_stmt_attr(stmt, SQL_ATTR_ROW_BIND_TYPE, 64usize as *mut c_void, 0),
                SQL_SUCCESS
            );
            let mut offset: isize = 8;
            assert_eq!(
                set_stmt_attr(
                    stmt,
                    SQL_ATTR_ROW_BIND_OFFSET_PTR,
                    std::ptr::addr_of_mut!(offset).cast(),
                    0
                ),
                SQL_SUCCESS
            );
            let mut data = [0xFFu8; 256];
            let mut indicators = [7isize; 24];
            assert_eq!(
                bind_col(
                    stmt,
                    1,
                    SQL_C_CHAR,
                    data.as_mut_ptr().cast(),
                    16,
                    indicators.as_mut_ptr(),
                ),
                SQL_SUCCESS
            );
            statuses = [0xFFFF; 3];
            fetched = 99;
            assert_eq!(fetch(stmt), SQL_SUCCESS);
            assert_eq!(fetched, 3);
            assert_eq!(statuses, [SQL_ROW_SUCCESS; 3]);
            assert_eq!(&data[8..14], b"Alice\0");
            assert_eq!(&data[72..76], b"Bob\0");
            assert_eq!(&data[136..142], b"Carol\0");
            assert_eq!([indicators[1], indicators[9], indicators[17]], [5, 3, 5]);

            // --- A NULL cell writes SQL_NULL_DATA in that row's indicator ---
            assert_eq!(close_cursor(stmt), SQL_SUCCESS);
            let mut null_query = b"select cast(null as int) as nullable_value\0".to_vec();
            assert_eq!(exec_direct(stmt, null_query.as_mut_ptr(), -3), SQL_SUCCESS);
            assert_eq!(
                set_stmt_attr(stmt, SQL_ATTR_ROW_ARRAY_SIZE, 3usize as *mut c_void, 0),
                SQL_SUCCESS
            );
            assert_eq!(
                set_stmt_attr(stmt, SQL_ATTR_ROW_BIND_TYPE, std::ptr::null_mut(), 0),
                SQL_SUCCESS
            );
            let mut data = [0xAAu8; 4];
            let mut indicators = [7isize; 3];
            assert_eq!(
                bind_col(
                    stmt,
                    1,
                    SQL_C_SLONG,
                    data.as_mut_ptr().cast(),
                    0,
                    indicators.as_mut_ptr(),
                ),
                SQL_SUCCESS
            );
            statuses = [0xFFFF; 3];
            fetched = 99;
            assert_eq!(fetch(stmt), SQL_SUCCESS);
            assert_eq!(fetched, 1);
            assert_eq!(statuses, [SQL_ROW_SUCCESS, SQL_ROW_NOROW, SQL_ROW_NOROW]);
            assert_eq!(indicators[0], SQL_NULL_DATA);
            assert_eq!(data, [0xAA; 4]);

            // --- No bindings still advances the rowset and writes statuses ---
            assert_eq!(close_cursor(stmt), SQL_SUCCESS);
            assert_eq!(exec_direct(stmt, query.as_mut_ptr(), -3), SQL_SUCCESS);
            assert_eq!(
                set_stmt_attr(stmt, SQL_ATTR_ROW_ARRAY_SIZE, 3usize as *mut c_void, 0),
                SQL_SUCCESS
            );
            assert_eq!(
                bind_col(
                    stmt,
                    1,
                    SQL_C_CHAR,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                ),
                SQL_SUCCESS
            );
            statuses = [0xFFFF; 3];
            fetched = 99;
            assert_eq!(fetch(stmt), SQL_SUCCESS);
            assert_eq!(fetched, 3);
            assert_eq!(statuses, [SQL_ROW_SUCCESS; 3]);

            assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
            assert_eq!(disconnect(dbc), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
        }
    });
}

/// Partial rowsets, end of result, `SQL_ATTR_MAX_ROWS`, a changed array size,
/// and null output pointers.
#[test]
fn fetch_block_rowset_end_and_max_rows_through_the_dll() {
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
        let disconnect: Symbol<'_, DisconnectFn> =
            unsafe { library.get(b"SQLDisconnect\0") }.expect("SQLDisconnect");
        let exec_direct: Symbol<'_, ExecDirectFn> =
            unsafe { library.get(b"SQLExecDirect\0") }.expect("SQLExecDirect");
        let fetch: Symbol<'_, FetchFn> = unsafe { library.get(b"SQLFetch\0") }.expect("SQLFetch");
        let close_cursor: Symbol<'_, CloseCursorFn> =
            unsafe { library.get(b"SQLCloseCursor\0") }.expect("SQLCloseCursor");
        let set_stmt_attr: Symbol<'_, SetAttrFn> =
            unsafe { library.get(b"SQLSetStmtAttr\0") }.expect("SQLSetStmtAttr");

        let mut env: SqlHandle = std::ptr::null_mut();
        let mut dbc: SqlHandle = std::ptr::null_mut();
        let mut stmt: SqlHandle = std::ptr::null_mut();
        // SAFETY: the driver owns whatever it allocates and the handles are
        // freed below.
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
        }

        let mut statuses = [0xFFFFu16; 3];
        let status_pointer = statuses.as_mut_ptr().cast::<c_void>();
        let mut fetched: usize = 99;
        let fetched_pointer = std::ptr::addr_of_mut!(fetched).cast::<c_void>();
        let mut revenue = b"select revenue from orders order by order_id\0".to_vec();
        let mut names = b"select name from customers order by customer_id\0".to_vec();

        // SAFETY: the statement is live and the buffers outlive the calls.
        unsafe {
            // --- Seven-row result: the third rowset is partial ---
            assert_eq!(
                set_stmt_attr(stmt, SQL_ATTR_ROW_ARRAY_SIZE, 3usize as *mut c_void, 0),
                SQL_SUCCESS
            );
            assert_eq!(
                set_stmt_attr(stmt, SQL_ATTR_ROW_STATUS_PTR, status_pointer, 0),
                SQL_SUCCESS
            );
            assert_eq!(
                set_stmt_attr(stmt, SQL_ATTR_ROWS_FETCHED_PTR, fetched_pointer, 0),
                SQL_SUCCESS
            );
            assert_eq!(exec_direct(stmt, revenue.as_mut_ptr(), -3), SQL_SUCCESS);
            statuses = [0xFFFF; 3];
            fetched = 99;
            assert_eq!(fetch(stmt), SQL_SUCCESS);
            assert_eq!((fetched, statuses), (3, [SQL_ROW_SUCCESS; 3]));
            statuses = [0xFFFF; 3];
            fetched = 99;
            assert_eq!(fetch(stmt), SQL_SUCCESS);
            assert_eq!((fetched, statuses), (3, [SQL_ROW_SUCCESS; 3]));
            statuses = [0xFFFF; 3];
            fetched = 99;
            assert_eq!(fetch(stmt), SQL_SUCCESS);
            assert_eq!(
                (fetched, statuses),
                (1, [SQL_ROW_SUCCESS, SQL_ROW_NOROW, SQL_ROW_NOROW])
            );
            fetched = 99;
            assert_eq!(fetch(stmt), SQL_NO_DATA);
            assert_eq!(fetched, 0);
            fetched = 99;
            assert_eq!(fetch(stmt), SQL_NO_DATA);
            assert_eq!(fetched, 0);

            // --- Six-row result: the fetch after the exact multiple is NoData ---
            assert_eq!(close_cursor(stmt), SQL_SUCCESS);
            assert_eq!(exec_direct(stmt, names.as_mut_ptr(), -3), SQL_SUCCESS);
            for _ in 0..2 {
                statuses = [0xFFFF; 3];
                fetched = 99;
                assert_eq!(fetch(stmt), SQL_SUCCESS);
                assert_eq!((fetched, statuses), (3, [SQL_ROW_SUCCESS; 3]));
            }
            fetched = 99;
            assert_eq!(fetch(stmt), SQL_NO_DATA);
            assert_eq!(fetched, 0);

            // --- MAX_ROWS caps the rowset and the next fetch is NoData ---
            assert_eq!(close_cursor(stmt), SQL_SUCCESS);
            assert_eq!(
                set_stmt_attr(stmt, SQL_ATTR_MAX_ROWS, 5usize as *mut c_void, 0),
                SQL_SUCCESS
            );
            assert_eq!(exec_direct(stmt, names.as_mut_ptr(), -3), SQL_SUCCESS);
            statuses = [0xFFFF; 3];
            fetched = 99;
            assert_eq!(fetch(stmt), SQL_SUCCESS);
            assert_eq!((fetched, statuses), (3, [SQL_ROW_SUCCESS; 3]));
            statuses = [0xFFFF; 3];
            fetched = 99;
            assert_eq!(fetch(stmt), SQL_SUCCESS);
            assert_eq!(
                (fetched, statuses),
                (2, [SQL_ROW_SUCCESS, SQL_ROW_SUCCESS, SQL_ROW_NOROW])
            );
            fetched = 99;
            assert_eq!(fetch(stmt), SQL_NO_DATA);
            assert_eq!(fetched, 0);
            assert_eq!(fetch(stmt), SQL_NO_DATA);

            // --- A changed array size sizes the next rowset ---
            assert_eq!(close_cursor(stmt), SQL_SUCCESS);
            assert_eq!(
                set_stmt_attr(stmt, SQL_ATTR_MAX_ROWS, std::ptr::null_mut(), 0),
                SQL_SUCCESS
            );
            assert_eq!(
                set_stmt_attr(stmt, SQL_ATTR_ROW_ARRAY_SIZE, 2usize as *mut c_void, 0),
                SQL_SUCCESS
            );
            assert_eq!(exec_direct(stmt, names.as_mut_ptr(), -3), SQL_SUCCESS);
            fetched = 99;
            assert_eq!(fetch(stmt), SQL_SUCCESS);
            assert_eq!(fetched, 2);
            assert_eq!(
                set_stmt_attr(stmt, SQL_ATTR_ROW_ARRAY_SIZE, 3usize as *mut c_void, 0),
                SQL_SUCCESS
            );
            statuses = [0xFFFF; 3];
            fetched = 99;
            assert_eq!(fetch(stmt), SQL_SUCCESS);
            assert_eq!((fetched, statuses), (3, [SQL_ROW_SUCCESS; 3]));
            statuses = [0xFFFF; 3];
            fetched = 99;
            assert_eq!(fetch(stmt), SQL_SUCCESS);
            assert_eq!(
                (fetched, statuses),
                (1, [SQL_ROW_SUCCESS, SQL_ROW_NOROW, SQL_ROW_NOROW])
            );
            fetched = 99;
            assert_eq!(fetch(stmt), SQL_NO_DATA);
            assert_eq!(fetched, 0);

            // --- Null status and rows-fetched pointers suppress the writes ---
            assert_eq!(close_cursor(stmt), SQL_SUCCESS);
            assert_eq!(
                set_stmt_attr(stmt, SQL_ATTR_ROW_STATUS_PTR, std::ptr::null_mut(), 0),
                SQL_SUCCESS
            );
            assert_eq!(
                set_stmt_attr(stmt, SQL_ATTR_ROWS_FETCHED_PTR, std::ptr::null_mut(), 0),
                SQL_SUCCESS
            );
            assert_eq!(exec_direct(stmt, names.as_mut_ptr(), -3), SQL_SUCCESS);
            assert_eq!(fetch(stmt), SQL_SUCCESS);

            assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
            assert_eq!(disconnect(dbc), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
        }
    });
}

/// Per-row warnings and errors: `01004`, `22002`, and `22003`, including the
/// all-error `SQL_ERROR` rule and the single-row case.
#[test]
fn fetch_block_rowset_row_errors_through_the_dll() {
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
        let disconnect: Symbol<'_, DisconnectFn> =
            unsafe { library.get(b"SQLDisconnect\0") }.expect("SQLDisconnect");
        let exec_direct: Symbol<'_, ExecDirectFn> =
            unsafe { library.get(b"SQLExecDirect\0") }.expect("SQLExecDirect");
        let fetch: Symbol<'_, FetchFn> = unsafe { library.get(b"SQLFetch\0") }.expect("SQLFetch");
        let bind_col: Symbol<'_, BindColFn> =
            unsafe { library.get(b"SQLBindCol\0") }.expect("SQLBindCol");
        let close_cursor: Symbol<'_, CloseCursorFn> =
            unsafe { library.get(b"SQLCloseCursor\0") }.expect("SQLCloseCursor");
        let set_stmt_attr: Symbol<'_, SetAttrFn> =
            unsafe { library.get(b"SQLSetStmtAttr\0") }.expect("SQLSetStmtAttr");
        let get_diag_rec: Symbol<'_, GetDiagRecFn> =
            unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");

        let mut env: SqlHandle = std::ptr::null_mut();
        let mut dbc: SqlHandle = std::ptr::null_mut();
        let mut stmt: SqlHandle = std::ptr::null_mut();
        // SAFETY: the driver owns whatever it allocates and the handles are
        // freed below.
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
        }

        let mut statuses = [0xFFFFu16; 3];
        let status_pointer = statuses.as_mut_ptr().cast::<c_void>();
        let mut fetched: usize = 99;
        let fetched_pointer = std::ptr::addr_of_mut!(fetched).cast::<c_void>();
        let mut names = b"select name from customers order by customer_id\0".to_vec();
        let mut null_query = b"select cast(null as int) as nullable_value\0".to_vec();
        let mut credit = b"select credit_limit from customers order by customer_id\0".to_vec();

        // SAFETY: the statement is live and the buffers outlive the calls.
        unsafe {
            assert_eq!(
                set_stmt_attr(stmt, SQL_ATTR_ROW_STATUS_PTR, status_pointer, 0),
                SQL_SUCCESS
            );
            assert_eq!(
                set_stmt_attr(stmt, SQL_ATTR_ROWS_FETCHED_PTR, fetched_pointer, 0),
                SQL_SUCCESS
            );

            // --- 01004: a short character target warns on every row ---
            assert_eq!(
                set_stmt_attr(stmt, SQL_ATTR_ROW_ARRAY_SIZE, 3usize as *mut c_void, 0),
                SQL_SUCCESS
            );
            assert_eq!(exec_direct(stmt, names.as_mut_ptr(), -3), SQL_SUCCESS);
            let mut data = [0xAAu8; 9];
            let mut indicators = [7isize; 3];
            assert_eq!(
                bind_col(
                    stmt,
                    1,
                    SQL_C_CHAR,
                    data.as_mut_ptr().cast(),
                    3,
                    indicators.as_mut_ptr(),
                ),
                SQL_SUCCESS
            );
            statuses = [0xFFFF; 3];
            fetched = 99;
            assert_eq!(fetch(stmt), SQL_SUCCESS_WITH_INFO);
            assert_eq!(
                diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
                *b"01004"
            );
            assert_eq!(fetched, 3);
            assert_eq!(statuses, [SQL_ROW_SUCCESS_WITH_INFO; 3]);
            assert_eq!(&data[..3], b"Al\0");
            assert_eq!(&data[3..6], b"Bo\0");
            assert_eq!(&data[6..9], b"Ca\0");
            assert_eq!(indicators, [5, 3, 5]);

            // --- 22002: NULL with no indicator is a row error ---
            assert_eq!(close_cursor(stmt), SQL_SUCCESS);
            assert_eq!(exec_direct(stmt, null_query.as_mut_ptr(), -3), SQL_SUCCESS);
            let mut data = [0xAAu8; 4];
            assert_eq!(
                bind_col(
                    stmt,
                    1,
                    SQL_C_SLONG,
                    data.as_mut_ptr().cast(),
                    0,
                    std::ptr::null_mut(),
                ),
                SQL_SUCCESS
            );
            statuses = [0xFFFF; 3];
            fetched = 99;
            assert_eq!(fetch(stmt), SQL_ERROR);
            assert_eq!(
                diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
                *b"22002"
            );
            assert_eq!(fetched, 1);
            assert_eq!(statuses, [SQL_ROW_ERROR, SQL_ROW_NOROW, SQL_ROW_NOROW]);
            assert_eq!(data, [0xAA; 4]);

            // --- 22003: all real rows error, then a mixed rowset ---
            assert_eq!(close_cursor(stmt), SQL_SUCCESS);
            assert_eq!(exec_direct(stmt, credit.as_mut_ptr(), -3), SQL_SUCCESS);
            let mut data = [0u8; 3];
            let mut indicators = [7isize; 3];
            assert_eq!(
                bind_col(
                    stmt,
                    1,
                    SQL_C_STINYINT,
                    data.as_mut_ptr().cast(),
                    0,
                    indicators.as_mut_ptr(),
                ),
                SQL_SUCCESS
            );
            statuses = [0xFFFF; 3];
            fetched = 99;
            assert_eq!(fetch(stmt), SQL_ERROR);
            assert_eq!(
                diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
                *b"22003"
            );
            assert_eq!(fetched, 3);
            assert_eq!(statuses, [SQL_ROW_ERROR; 3]);
            statuses = [0xFFFF; 3];
            fetched = 99;
            assert_eq!(fetch(stmt), SQL_SUCCESS_WITH_INFO);
            assert_eq!(fetched, 3);
            assert_eq!(statuses, [SQL_ROW_ERROR, SQL_ROW_ERROR, SQL_ROW_SUCCESS]);

            // --- R = 1 with an error row stays SQL_ERROR ---
            assert_eq!(close_cursor(stmt), SQL_SUCCESS);
            assert_eq!(
                set_stmt_attr(
                    stmt,
                    SQL_ATTR_ROW_ARRAY_SIZE,
                    std::ptr::without_provenance_mut(1),
                    0
                ),
                SQL_SUCCESS
            );
            assert_eq!(exec_direct(stmt, credit.as_mut_ptr(), -3), SQL_SUCCESS);
            let mut statuses = [0xFFFFu16; 1];
            let status_pointer = statuses.as_mut_ptr().cast::<c_void>();
            assert_eq!(
                set_stmt_attr(stmt, SQL_ATTR_ROW_STATUS_PTR, status_pointer, 0),
                SQL_SUCCESS
            );
            let mut fetched: usize = 99;
            let fetched_pointer = std::ptr::addr_of_mut!(fetched).cast::<c_void>();
            assert_eq!(
                set_stmt_attr(stmt, SQL_ATTR_ROWS_FETCHED_PTR, fetched_pointer, 0),
                SQL_SUCCESS
            );
            assert_eq!(fetch(stmt), SQL_ERROR);
            assert_eq!(
                diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
                *b"22003"
            );
            assert_eq!(fetched, 1);
            assert_eq!(statuses, [SQL_ROW_ERROR]);

            assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
            assert_eq!(disconnect(dbc), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
        }
    });
}

/// The current row after a block fetch is the first row of the rowset, the
/// `SQLGetData` `HY109` gate, and the rowset size back at 1.
#[test]
fn fetch_block_rowset_getdata_and_row_number_through_the_dll() {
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
        let disconnect: Symbol<'_, DisconnectFn> =
            unsafe { library.get(b"SQLDisconnect\0") }.expect("SQLDisconnect");
        let exec_direct: Symbol<'_, ExecDirectFn> =
            unsafe { library.get(b"SQLExecDirect\0") }.expect("SQLExecDirect");
        let fetch: Symbol<'_, FetchFn> = unsafe { library.get(b"SQLFetch\0") }.expect("SQLFetch");
        let get_data: Symbol<'_, GetDataFn> =
            unsafe { library.get(b"SQLGetData\0") }.expect("SQLGetData");
        let get_info: Symbol<'_, GetInfoFn> =
            unsafe { library.get(b"SQLGetInfo\0") }.expect("SQLGetInfo");
        let set_stmt_attr: Symbol<'_, SetAttrFn> =
            unsafe { library.get(b"SQLSetStmtAttr\0") }.expect("SQLSetStmtAttr");
        let get_stmt_attr: Symbol<'_, GetAttrFn> =
            unsafe { library.get(b"SQLGetStmtAttr\0") }.expect("SQLGetStmtAttr");
        let get_diag_rec: Symbol<'_, GetDiagRecFn> =
            unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");

        let mut env: SqlHandle = std::ptr::null_mut();
        let mut dbc: SqlHandle = std::ptr::null_mut();
        let mut stmt: SqlHandle = std::ptr::null_mut();
        // SAFETY: the driver owns whatever it allocates and the handles are
        // freed below.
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
        }

        let mut query = b"select name from customers order by customer_id\0".to_vec();
        let row_number = |stmt: SqlHandle| get_stmt_ulen(*get_stmt_attr, stmt, SQL_ATTR_ROW_NUMBER);

        // SAFETY: the statement is live and the buffers outlive the calls.
        unsafe {
            assert_eq!(exec_direct(stmt, query.as_mut_ptr(), -3), SQL_SUCCESS);
            assert_eq!(
                set_stmt_attr(stmt, SQL_ATTR_ROW_ARRAY_SIZE, 3usize as *mut c_void, 0),
                SQL_SUCCESS
            );

            assert_eq!(fetch(stmt), SQL_SUCCESS);
            assert_eq!(row_number(stmt), (SQL_SUCCESS, 1));
            assert_eq!(fetch(stmt), SQL_SUCCESS);
            assert_eq!(row_number(stmt), (SQL_SUCCESS, 4));

            // The gate precedes the column and C-type checks.
            let mut data = [0u8; 64];
            let mut indicator: isize = 0;
            for (column, target_type) in [(1u16, SQL_C_CHAR), (99, SQL_C_CHAR), (1, 4)] {
                assert_eq!(
                    get_data(
                        stmt,
                        column,
                        target_type,
                        data.as_mut_ptr().cast(),
                        data.len() as isize,
                        &mut indicator,
                    ),
                    SQL_ERROR
                );
                assert_eq!(
                    diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
                    *b"HY109"
                );
            }

            // Back at 1, SQLGetData reads the first row of the last rowset.
            assert_eq!(
                set_stmt_attr(
                    stmt,
                    SQL_ATTR_ROW_ARRAY_SIZE,
                    std::ptr::without_provenance_mut(1),
                    0
                ),
                SQL_SUCCESS
            );
            let mut data = [0u8; 64];
            let mut indicator: isize = 0;
            assert_eq!(
                get_data(
                    stmt,
                    1,
                    SQL_C_CHAR,
                    data.as_mut_ptr().cast(),
                    data.len() as isize,
                    &mut indicator,
                ),
                SQL_SUCCESS
            );
            assert_eq!(indicator, 3);
            assert_eq!(&data[..4], b"Dan\0");

            // Past the end, SQL_ATTR_ROW_NUMBER is 24000.
            assert_eq!(fetch(stmt), SQL_NO_DATA);
            assert_eq!(row_number(stmt).0, SQL_ERROR);
            assert_eq!(
                diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
                *b"24000"
            );

            // SQL_GETDATA_EXTENSIONS advertises ANY_COLUMN | ANY_ORDER | BLOCK |
            // OUTPUT_PARAMS.
            let mut mask: u32 = 0;
            let mut length: i16 = 0;
            assert_eq!(
                get_info(
                    dbc,
                    SQL_GETDATA_EXTENSIONS,
                    (&mut mask as *mut u32).cast(),
                    std::mem::size_of::<u32>() as i16,
                    &mut length,
                ),
                SQL_SUCCESS
            );
            assert_eq!(mask, 23);

            assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
            assert_eq!(disconnect(dbc), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
        }
    });
}

/// The wide statement-attribute forms share the ANSI rowset store.
#[test]
fn wide_stmt_attr_block_attributes_through_the_dll() {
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
        let set_stmt_attr_w: Symbol<'_, SetAttrFn> =
            unsafe { library.get(b"SQLSetStmtAttrW\0") }.expect("SQLSetStmtAttrW");
        let get_stmt_attr_w: Symbol<'_, GetAttrFn> =
            unsafe { library.get(b"SQLGetStmtAttrW\0") }.expect("SQLGetStmtAttrW");
        let get_diag_rec: Symbol<'_, GetDiagRecFn> =
            unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");

        let mut env: SqlHandle = std::ptr::null_mut();
        let mut dbc: SqlHandle = std::ptr::null_mut();
        let mut stmt: SqlHandle = std::ptr::null_mut();
        // SAFETY: the driver owns whatever it allocates and the handles are
        // freed below.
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
        }

        let get = |stmt: SqlHandle| get_stmt_ulen(*get_stmt_attr_w, stmt, SQL_ATTR_ROW_ARRAY_SIZE);
        assert_eq!(get(stmt), (SQL_SUCCESS, 1));

        // SAFETY: the statement is live and integer attributes are passed by
        // value in ValuePtr.
        unsafe {
            assert_eq!(
                set_stmt_attr_w(stmt, SQL_ATTR_ROW_ARRAY_SIZE, 4usize as *mut c_void, 0),
                SQL_SUCCESS
            );
            assert_eq!(get(stmt), (SQL_SUCCESS, 4));
            assert_eq!(
                set_stmt_attr_w(stmt, SQL_ATTR_ROW_ARRAY_SIZE, std::ptr::null_mut(), 0),
                SQL_ERROR
            );
            assert_eq!(
                diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
                *b"HY024"
            );
            assert_eq!(get(stmt), (SQL_SUCCESS, 4));

            let mut status_cell = [0u16; 3];
            let status_pointer = status_cell.as_mut_ptr().cast::<c_void>();
            let mut fetched_cell: usize = 0;
            let fetched_pointer = std::ptr::addr_of_mut!(fetched_cell).cast::<c_void>();
            for (attribute, pointer) in [
                (SQL_ATTR_ROW_STATUS_PTR, status_pointer),
                (SQL_ATTR_ROWS_FETCHED_PTR, fetched_pointer),
            ] {
                assert_eq!(
                    get_stmt_pointer(*get_stmt_attr_w, stmt, attribute),
                    (SQL_SUCCESS, std::ptr::null_mut())
                );
                assert_eq!(set_stmt_attr_w(stmt, attribute, pointer, 0), SQL_SUCCESS);
                assert_eq!(
                    get_stmt_pointer(*get_stmt_attr_w, stmt, attribute),
                    (SQL_SUCCESS, pointer)
                );
                assert_eq!(
                    set_stmt_attr_w(stmt, attribute, std::ptr::null_mut(), 0),
                    SQL_SUCCESS
                );
                assert_eq!(
                    get_stmt_pointer(*get_stmt_attr_w, stmt, attribute),
                    (SQL_SUCCESS, std::ptr::null_mut())
                );
            }

            assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
        }
    });
}

/// `SQLNativeSql` returns the normalized `CP_ACP` text; truncation, the null
/// output pointer, and `TextLength2Ptr` are all measured on the normalized
/// text.
#[test]
fn native_sql_returns_normalized_text() {
    let temp = tempfile::tempdir().expect("tempdir");
    let report = temp.path().join("report.log");
    let report_text = report.to_str().expect("report path").to_owned();
    let input = encode_ansi("SELECT [café], 'naïve €' FROM t");
    let expected = encode_ansi("SELECT \"café\", 'naïve €' FROM t");
    assert_ne!(input, expected);

    with_mock_env(
        "",
        &[("MOCK_SIDECAR_REPORT", report_text.as_str())],
        |library| {
            let handles = alloc_pair(library);
            assert_eq!(sql_connect(library, handles.dbc, "", ""), SQL_SUCCESS);

            let native_sql: Symbol<'_, NativeSqlFn> =
                unsafe { library.get(b"SQLNativeSql\0") }.expect("SQLNativeSql");
            let get_diag_rec: Symbol<'_, GetDiagRecFn> =
                unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");

            let before = std::fs::read_to_string(&report).unwrap_or_default();
            let mut text = input.clone();
            let mut length: i32 = -1;

            // Exact fit: the normalized bytes are returned and the non-ASCII
            // characters survive the CP_ACP round trip.
            let mut out = vec![0xAAu8; expected.len() + 1];
            // SAFETY: the connection is live and the buffers outlive the call.
            let return_code = unsafe {
                native_sql(
                    handles.dbc,
                    text.as_mut_ptr(),
                    input.len() as i32,
                    out.as_mut_ptr(),
                    out.len() as i32,
                    &mut length,
                )
            };
            assert_eq!(return_code, SQL_SUCCESS);
            assert_eq!(length, expected.len() as i32);
            assert_eq!(&out[..expected.len()], expected.as_slice());
            assert_eq!(out[expected.len()], 0);
            assert_eq!(
                decode_ansi(&out[..expected.len()]),
                "SELECT \"café\", 'naïve €' FROM t"
            );

            // One byte below the normalized length truncates and warns 01004,
            // measured on the normalized text.
            let mut short = vec![0xAAu8; expected.len() + 1];
            // SAFETY: the buffers outlive the call.
            let return_code = unsafe {
                native_sql(
                    handles.dbc,
                    text.as_mut_ptr(),
                    input.len() as i32,
                    short.as_mut_ptr(),
                    expected.len() as i32 - 1,
                    &mut length,
                )
            };
            assert_eq!(return_code, SQL_SUCCESS_WITH_INFO);
            assert_eq!(
                diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, handles.dbc),
                *b"01004"
            );
            assert_eq!(length, expected.len() as i32);
            assert_eq!(
                &short[..expected.len() - 2],
                &expected[..expected.len() - 2]
            );
            assert_eq!(short[expected.len() - 2], 0);

            // A null output pointer with a negative BufferLength succeeds and
            // reports the full normalized length.
            // SAFETY: the buffers outlive the call.
            let return_code = unsafe {
                native_sql(
                    handles.dbc,
                    text.as_mut_ptr(),
                    input.len() as i32,
                    std::ptr::null_mut(),
                    -1,
                    &mut length,
                )
            };
            assert_eq!(return_code, SQL_SUCCESS);
            assert_eq!(length, expected.len() as i32);

            assert_eq!(std::fs::read_to_string(&report).unwrap_or_default(), before);
            free_pair(library, &handles);
        },
    );
}

/// The wide `SQLNativeSqlW` input with a lone high surrogate in a bracketed
/// identifier: 18 units.
fn surrogate_native_sql_input() -> Vec<u16> {
    "SELECT ["
        .encode_utf16()
        .chain([0xD800u16])
        .chain("a] FROM t".encode_utf16())
        .collect()
}

/// The normalized form of [`surrogate_native_sql_input`] per the golden
/// `wide_lone_surrogate_in_bracket_identifier`: the bracket identifier becomes
/// a double-quoted one and the plain `t` is unchanged, so the unit count stays
/// 18 with the lone surrogate at index 8.
fn surrogate_native_sql_expected() -> Vec<u16> {
    "SELECT \""
        .encode_utf16()
        .chain([0xD800u16])
        .chain("a\" FROM t".encode_utf16())
        .collect()
}

/// `SQLNativeSqlW` returns normalized units, preserving a lone surrogate end to
/// end; truncation is measured on the normalized units.
#[test]
fn native_sql_w_returns_normalized_units() {
    let temp = tempfile::tempdir().expect("tempdir");
    let report = temp.path().join("report.log");
    let report_text = report.to_str().expect("report path").to_owned();
    let input = surrogate_native_sql_input();
    let expected = surrogate_native_sql_expected();
    assert_eq!(input.len(), 18);
    assert_eq!(expected.len(), 18);
    assert_ne!(input, expected);

    with_mock_env(
        "",
        &[("MOCK_SIDECAR_REPORT", report_text.as_str())],
        |library| {
            let handles = alloc_pair(library);
            assert_eq!(sql_connect(library, handles.dbc, "", ""), SQL_SUCCESS);

            let native_sql_w: Symbol<'_, NativeSqlWFn> =
                unsafe { library.get(b"SQLNativeSqlW\0") }.expect("SQLNativeSqlW");
            let get_diag_rec: Symbol<'_, GetDiagRecFn> =
                unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");

            let before = std::fs::read_to_string(&report).unwrap_or_default();
            let mut text = input.clone();
            let mut length: i32 = -1;

            // Full normalized text: the lone surrogate survives end to end.
            let mut out = [0xAAAAu16; 32];
            // SAFETY: the connection is live and the buffers outlive the call.
            let return_code = unsafe {
                native_sql_w(
                    handles.dbc,
                    text.as_mut_ptr(),
                    input.len() as i32,
                    out.as_mut_ptr(),
                    out.len() as i32,
                    &mut length,
                )
            };
            assert_eq!(return_code, SQL_SUCCESS);
            assert_eq!(length, 18);
            assert_eq!(&out[..18], expected.as_slice());
            assert_eq!(out[8], 0xD800);
            assert_eq!(out[18], 0);

            // A 10-unit BufferLength keeps the first 9 units plus the NUL and
            // warns 01004, measuring the full normalized unit count.
            let mut short = [0xAAAAu16; 16];
            // SAFETY: the buffers outlive the call.
            let return_code = unsafe {
                native_sql_w(
                    handles.dbc,
                    text.as_mut_ptr(),
                    input.len() as i32,
                    short.as_mut_ptr(),
                    10,
                    &mut length,
                )
            };
            assert_eq!(return_code, SQL_SUCCESS_WITH_INFO);
            assert_eq!(
                diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, handles.dbc),
                *b"01004"
            );
            assert_eq!(length, 18);
            assert_eq!(&short[..9], &expected[..9]);
            assert_eq!(short[9], 0);

            assert_eq!(std::fs::read_to_string(&report).unwrap_or_default(), before);
            free_pair(library, &handles);
        },
    );
}
