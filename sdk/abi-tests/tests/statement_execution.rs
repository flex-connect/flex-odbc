#![allow(non_snake_case)]
// ABI test binaries are test-only; clippy's test allowances do not cover
// helper functions outside `#[test]`, and the DLL calls are raw C ABI.
#![allow(clippy::expect_used, clippy::panic, clippy::undocumented_unsafe_blocks)]
#![allow(clippy::too_many_lines)]

mod common;

use common::*;
use flex_odbc::platform::{decode_ansi, encode_ansi};

/// `SQLExecDirectW` through the real DLL: UTF-16 text, `SQLWCHAR`-counted
/// lengths, the shared validation order, the sidecar round trip, and statement
/// reuse.
#[test]
fn exec_direct_w_through_the_dll() {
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
    env_guard.set("MOCK_SIDECAR_SQLSTATE", "42S02");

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
    let num_result_cols: Symbol<'_, NumResultColsFn> =
        unsafe { library.get(b"SQLNumResultCols\0") }.expect("SQLNumResultCols");
    let describe_col: Symbol<'_, DescribeColFn> =
        unsafe { library.get(b"SQLDescribeCol\0") }.expect("SQLDescribeCol");
    let fetch: Symbol<'_, FetchFn> = unsafe { library.get(b"SQLFetch\0") }.expect("SQLFetch");
    let get_data: Symbol<'_, GetDataFn> =
        unsafe { library.get(b"SQLGetData\0") }.expect("SQLGetData");

    // The mock logs one `request exec_direct` line per frame. The text is not
    // echoed, so the row effect is the behavioral oracle.
    let exec_direct_frames = || -> usize {
        std::fs::read_to_string(&report)
            .unwrap_or_default()
            .lines()
            .filter(|line| *line == "request exec_direct")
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
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);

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

        let mut count: i16 = -1;
        let mut value = [0u8; 64];
        let mut indicator: isize = 0;

        // 1. A UTF-16 modeled query with SQL_NTS executes, and the mock's
        // column metadata and six rows come back.
        let mut select = wide("select name from customers order by customer_id");
        let mut frames = exec_direct_frames();
        assert_eq!(exec_direct_w(stmt, select.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(exec_direct_frames(), frames + 1);
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 1);

        let mut name = [0u8; 32];
        let mut name_length: i16 = -1;
        let mut data_type: i16 = 0;
        let mut column_size: usize = 0;
        let mut decimal_digits: i16 = 0;
        let mut nullable: i16 = 0;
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
        assert_eq!(name_length, 4);
        assert_eq!(&name[..4], b"name");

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
        assert_eq!(indicator, 5);
        assert_eq!(&value[..6], b"Alice\0");
        for _ in 0..5 {
            assert_eq!(fetch(stmt), SQL_SUCCESS);
        }
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(fetch(stmt), SQL_NO_DATA);

        // 2. An explicit SQLWCHAR length selects the prefix and excludes the
        // trailing ` where 1 = 0` that would empty the result.
        let prefix = "select name from customers order by customer_id";
        let mut prefix_buffer = wide("select name from customers order by customer_id where 1 = 0");
        frames = exec_direct_frames();
        assert_eq!(
            exec_direct_w(
                stmt,
                prefix_buffer.as_mut_ptr(),
                prefix.encode_utf16().count() as i32,
            ),
            SQL_SUCCESS
        );
        assert_eq!(exec_direct_frames(), frames + 1);
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 1);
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
        assert_eq!(&value[..6], b"Alice\0");

        // 3. SQL_NTS stops at the first NUL unit; the trailing units never
        // reach the sidecar.
        let mut nul_stop: Vec<u16> = "select name from customers order by customer_id"
            .encode_utf16()
            .collect();
        nul_stop.push(0);
        nul_stop.extend(" where 1 = 0".encode_utf16());
        assert_eq!(exec_direct_w(stmt, nul_stop.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 1);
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
        assert_eq!(&value[..6], b"Alice\0");

        // 4. A trailing non-ASCII comment decodes without corrupting the query.
        let mut commented = wide("select name from customers order by customer_id -- café");
        assert_eq!(exec_direct_w(stmt, commented.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 1);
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
        assert_eq!(&value[..6], b"Alice\0");

        // 5. An empty UTF-16 string with SQL_NTS is forwarded, not rejected.
        let mut empty = wide("");
        frames = exec_direct_frames();
        assert_eq!(exec_direct_w(stmt, empty.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(exec_direct_frames(), frames + 1);

        // 6. A null pointer is HY009 before the length check; -5 is not HY090.
        frames = exec_direct_frames();
        assert_eq!(exec_direct_w(stmt, std::ptr::null_mut(), -5), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY009"
        );
        assert_eq!(exec_direct_frames(), frames);

        // 7. A non-null text with TextLength 0 is HY090; no frame is sent.
        let mut one = wide("select 1");
        frames = exec_direct_frames();
        assert_eq!(exec_direct_w(stmt, one.as_mut_ptr(), 0), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );
        assert_eq!(exec_direct_frames(), frames);

        // 8. A negative TextLength other than SQL_NTS is HY090.
        frames = exec_direct_frames();
        assert_eq!(exec_direct_w(stmt, one.as_mut_ptr(), -5), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );
        assert_eq!(exec_direct_frames(), frames);

        // 9. Statement text has its own cap: 600,000 units (above the old
        // 524,288-unit string cap) succeeds and sends one frame; a length above
        // MAX_STATEMENT_UNITS is HY000 without reading the buffer.
        let mut long_statement = vec![b' ' as u16; 600_000];
        frames = exec_direct_frames();
        assert_eq!(
            exec_direct_w(stmt, long_statement.as_mut_ptr(), 600_000),
            SQL_SUCCESS
        );
        assert_eq!(exec_direct_frames(), frames + 1);

        let mut tiny = [b'a' as u16; 8];
        frames = exec_direct_frames();
        assert_eq!(
            exec_direct_w(stmt, tiny.as_mut_ptr(), 33_521_665),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY000"
        );
        assert_eq!(exec_direct_frames(), frames);

        // 10. A second execute replaces the open cursor (no 24000); a
        // non-query then reports 0 columns.
        assert_eq!(exec_direct_w(stmt, select.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(exec_direct_w(stmt, select.as_mut_ptr(), -3), SQL_SUCCESS);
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
        assert_eq!(&value[..6], b"Alice\0");

        let mut non_query =
            wide("create table row_count_temp (id int not null, name varchar(20) null)");
        assert_eq!(exec_direct_w(stmt, non_query.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 0);

        // 11. FAIL reaches the sidecar and its 42S02 maps through
        // handle_operation.
        let mut failing = wide("select 1 FAIL");
        frames = exec_direct_frames();
        assert_eq!(exec_direct_w(stmt, failing.as_mut_ptr(), -3), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"42S02"
        );
        assert_eq!(exec_direct_frames(), frames + 1);

        // 12. A null STMT, a freed STMT, and a statement after SQLDisconnect are
        // invalid handles with no diagnostic.
        assert_eq!(
            exec_direct_w(std::ptr::null_mut(), select.as_mut_ptr(), -3),
            SQL_INVALID_HANDLE
        );
        let mut freed_stmt: SqlHandle = std::ptr::null_mut();
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut freed_stmt), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_STMT, freed_stmt), SQL_SUCCESS);
        assert_eq!(
            exec_direct_w(freed_stmt, select.as_mut_ptr(), -3),
            SQL_INVALID_HANDLE
        );
        let mut disconnected_stmt: SqlHandle = std::ptr::null_mut();
        assert_eq!(
            alloc(SQL_HANDLE_STMT, dbc, &mut disconnected_stmt),
            SQL_SUCCESS
        );
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(
            exec_direct_w(disconnected_stmt, select.as_mut_ptr(), -3),
            SQL_INVALID_HANDLE
        );

        // SQLDisconnect invalidated the live statement handles, so only the
        // connection and environment remain to free.
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }

    env_guard.remove("MOCK_SIDECAR_SQLSTATE");
    env_guard.remove("MOCK_SIDECAR_REPORT");
}

#[test]
fn num_result_cols_through_the_dll() {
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
    let num_result_cols: Symbol<'_, NumResultColsFn> =
        unsafe { library.get(b"SQLNumResultCols\0") }.expect("SQLNumResultCols");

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

        // Before any execution the call is a function-sequence error.
        assert_eq!(num_result_cols(stmt, &mut count), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );

        // The two-column select reports 2 through the DLL.
        let mut text = b"select customer_id, name from customers order by customer_id\0".to_vec();
        assert_eq!(exec_direct(stmt, text.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 2);

        // A successful non-query reports 0.
        let mut non_query =
            b"create table row_count_temp (id int not null, name varchar(20) null)\0".to_vec();
        assert_eq!(exec_direct(stmt, non_query.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 0);

        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

#[test]
fn more_results_through_the_dll() {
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
    let prepared: Symbol<'_, PrepareFn> =
        unsafe { library.get(b"SQLPrepare\0") }.expect("SQLPrepare");
    let execute: Symbol<'_, ExecuteFn> =
        unsafe { library.get(b"SQLExecute\0") }.expect("SQLExecute");
    let exec_direct: Symbol<'_, ExecDirectFn> =
        unsafe { library.get(b"SQLExecDirect\0") }.expect("SQLExecDirect");
    let more_results: Symbol<'_, MoreResultsFn> =
        unsafe { library.get(b"SQLMoreResults\0") }.expect("SQLMoreResults");
    let close_cursor: Symbol<'_, CloseCursorFn> =
        unsafe { library.get(b"SQLCloseCursor\0") }.expect("SQLCloseCursor");
    let row_count: Symbol<'_, RowCountFn> =
        unsafe { library.get(b"SQLRowCount\0") }.expect("SQLRowCount");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut count: isize = 0;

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

        // A never-executed statement and a prepared-but-not-executed batch
        // report no more results without a request.
        assert_eq!(more_results(stmt), SQL_NO_DATA);
        let mut batch = b"select customer_id, name from customers where customer_id <= 2 order by customer_id; select order_id, customer_id, revenue from orders where order_id <= 1003 order by order_id\0".to_vec();
        assert_eq!(prepared(stmt, batch.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(more_results(stmt), SQL_NO_DATA);

        // Advancing a prepared batch installs the second set, then exhausts.
        assert_eq!(execute(stmt), SQL_SUCCESS);
        assert_eq!(more_results(stmt), SQL_SUCCESS);
        assert_eq!(row_count(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, -1);
        assert_eq!(more_results(stmt), SQL_NO_DATA);
        assert_eq!(more_results(stmt), SQL_NO_DATA);

        // A row-count-only intermediate DML advances with SQL_SUCCESS and
        // caches its affected rows.
        let mut with_dml = b"select customer_id, name from customers where customer_id <= 2 order by customer_id; update customers set name = name where customer_id <= 3; select order_id, customer_id, revenue from orders where order_id <= 1003 order by order_id\0".to_vec();
        assert_eq!(exec_direct(stmt, with_dml.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(more_results(stmt), SQL_SUCCESS);
        assert_eq!(row_count(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 3);
        assert_eq!(more_results(stmt), SQL_SUCCESS);
        assert_eq!(more_results(stmt), SQL_NO_DATA);

        // A zero-row searched DML still advances with SQL_SUCCESS, but the
        // host's SQLRowCount follows the reference and reports SQL_NO_DATA.
        let mut zero_row = b"select customer_id, name from customers where customer_id <= 2 order by customer_id; update customers set name = name where 1 = 0; select order_id, customer_id, revenue from orders where order_id <= 1003 order by order_id\0".to_vec();
        assert_eq!(exec_direct(stmt, zero_row.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(more_results(stmt), SQL_SUCCESS);
        count = -1;
        assert_eq!(row_count(stmt, &mut count), SQL_NO_DATA);
        assert_eq!(count, 0);
        assert_eq!(more_results(stmt), SQL_SUCCESS);
        assert_eq!(more_results(stmt), SQL_NO_DATA);

        // Closing the cursor discards the remaining sets; the batch re-runs.
        let mut two_sets = b"select customer_id, name from customers where customer_id <= 2 order by customer_id; select order_id, customer_id, revenue from orders where order_id <= 1003 order by order_id\0".to_vec();
        assert_eq!(exec_direct(stmt, two_sets.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(more_results(stmt), SQL_NO_DATA);
        assert_eq!(exec_direct(stmt, two_sets.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(more_results(stmt), SQL_SUCCESS);

        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(more_results(stmt), SQL_INVALID_HANDLE);

        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

#[test]
fn row_count_through_the_dll() {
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
    let close_cursor: Symbol<'_, CloseCursorFn> =
        unsafe { library.get(b"SQLCloseCursor\0") }.expect("SQLCloseCursor");
    let row_count: Symbol<'_, RowCountFn> =
        unsafe { library.get(b"SQLRowCount\0") }.expect("SQLRowCount");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut count: isize = 0;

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

        // Before any execution the call is a function-sequence error.
        assert_eq!(row_count(stmt, &mut count), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );

        // A non-empty SELECT reports -1; fetching to the end does not change
        // the count cached at execute time.
        let mut text = b"select customer_id from customers order by customer_id\0".to_vec();
        assert_eq!(exec_direct(stmt, text.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(row_count(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, -1);
        loop {
            match fetch(stmt) {
                SQL_SUCCESS => {}
                SQL_NO_DATA => break,
                other => panic!("SQLFetch returned {other}"),
            }
        }
        assert_eq!(row_count(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, -1);

        // A zero-row SELECT reports 0; a successful non-query reports -1.
        let mut empty = b"select customer_id from customers where 1 = 0\0".to_vec();
        assert_eq!(exec_direct(stmt, empty.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(row_count(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 0);

        let mut non_query =
            b"create table row_count_temp (id int not null, name varchar(20) null)\0".to_vec();
        assert_eq!(exec_direct(stmt, non_query.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(row_count(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, -1);

        // A null output pointer is not dereferenced.
        let mut text = b"select customer_id from customers order by customer_id\0".to_vec();
        assert_eq!(exec_direct(stmt, text.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(row_count(stmt, std::ptr::null_mut()), SQL_SUCCESS);

        // Closing the cursor resets the statement to unexecuted.
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(row_count(stmt, &mut count), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );

        // SQLDisconnect invalidates live statement handles.
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(row_count(stmt, &mut count), SQL_INVALID_HANDLE);

        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

#[test]
fn close_cursor_follows_the_captured_states() {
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
    let close_cursor: Symbol<'_, CloseCursorFn> =
        unsafe { library.get(b"SQLCloseCursor\0") }.expect("SQLCloseCursor");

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

        // No cursor has been opened: SQLCloseCursor is 24000, unlike
        // SQLFreeStmt(SQL_CLOSE), which succeeds with no cursor.
        assert_eq!(close_cursor(stmt), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"24000"
        );

        // Executing opens the cursor; close succeeds and discards it, so a
        // second close is an invalid cursor state.
        let mut text = b"select customer_id from customers order by customer_id\0".to_vec();
        assert_eq!(exec_direct(stmt, text.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(close_cursor(stmt), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"24000"
        );

        // A closed statement is still executable and opens a new cursor.
        assert_eq!(exec_direct(stmt, text.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // SQLDisconnect invalidates the connection's live statements (ADR 0045 D1).
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(close_cursor(stmt), SQL_INVALID_HANDLE);

        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

#[test]
fn close_cursor_releases_the_sidecar_slot() {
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
    let exec_direct: Symbol<'_, ExecDirectFn> =
        unsafe { library.get(b"SQLExecDirect\0") }.expect("SQLExecDirect");
    let close_cursor: Symbol<'_, CloseCursorFn> =
        unsafe { library.get(b"SQLCloseCursor\0") }.expect("SQLCloseCursor");

    let free_cursor_frames = || -> usize {
        std::fs::read_to_string(&report)
            .unwrap_or_default()
            .lines()
            .filter(|line| line.starts_with("free_cursor "))
            .count()
    };

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut first: SqlHandle = std::ptr::null_mut();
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
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut first), SQL_SUCCESS);
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut second), SQL_SUCCESS);

        // No cursor open: SQLCloseCursor is 24000 and sends nothing.
        assert_eq!(close_cursor(first), SQL_ERROR);
        assert_eq!(free_cursor_frames(), 0);

        let mut text = b"select customer_id from customers order by customer_id\0".to_vec();
        assert_eq!(exec_direct(first, text.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(exec_direct(second, text.as_mut_ptr(), -3), SQL_ERROR);

        // A close releases the sidecar slot, so the second statement executes.
        assert_eq!(close_cursor(first), SQL_SUCCESS);
        assert_eq!(free_cursor_frames(), 1);
        assert_eq!(exec_direct(second, text.as_mut_ptr(), -3), SQL_SUCCESS);

        assert_eq!(free(SQL_HANDLE_STMT, first), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_STMT, second), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

/// `SQLPrepare` through the real DLL: input validation, the prepared-state
/// metadata, and the open-cursor gate.
#[test]
fn prepare_through_the_dll() {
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
    let num_result_cols: Symbol<'_, NumResultColsFn> =
        unsafe { library.get(b"SQLNumResultCols\0") }.expect("SQLNumResultCols");
    let close_cursor: Symbol<'_, CloseCursorFn> =
        unsafe { library.get(b"SQLCloseCursor\0") }.expect("SQLCloseCursor");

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

        // A null pointer is HY009 and a negative length is HY090.
        assert_eq!(prepare(stmt, std::ptr::null_mut(), -3), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY009"
        );
        let mut text = b"select 1\0".to_vec();
        assert_eq!(prepare(stmt, text.as_mut_ptr(), -5), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );

        // A prepared SELECT installs its IRD without executing.
        let mut select = b"select customer_id, name from customers order by customer_id\0".to_vec();
        assert_eq!(prepare(stmt, select.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 2);

        // A prepared non-query reports 0 columns.
        let mut non_query =
            b"create table row_count_temp (id int not null, name varchar(20) null)\0".to_vec();
        assert_eq!(prepare(stmt, non_query.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 0);

        // SQLExecDirect opens a cursor; prepare over it is 24000. Closing the
        // cursor makes the statement preparable again.
        assert_eq!(exec_direct(stmt, select.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(prepare(stmt, non_query.as_mut_ptr(), -3), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"24000"
        );
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(prepare(stmt, non_query.as_mut_ptr(), -3), SQL_SUCCESS);

        // A null handle is invalid, and disconnect invalidates the statement.
        assert_eq!(
            prepare(std::ptr::null_mut(), non_query.as_mut_ptr(), -3),
            SQL_INVALID_HANDLE
        );
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(
            prepare(stmt, non_query.as_mut_ptr(), -3),
            SQL_INVALID_HANDLE
        );

        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

/// `SQLPrepareW` through the real DLL: UTF-16 text, `SQLWCHAR`-counted
/// lengths, the shared validation order, the prepared-state metadata, and the
/// sidecar round trip (whose `prepare` report echoes the decoded query).
#[test]
fn prepare_w_through_the_dll() {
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
    env_guard.set("MOCK_SIDECAR_SQLSTATE", "42S02");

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
    let prepare_w: Symbol<'_, PrepareWFn> =
        unsafe { library.get(b"SQLPrepareW\0") }.expect("SQLPrepareW");
    let exec_direct: Symbol<'_, ExecDirectFn> =
        unsafe { library.get(b"SQLExecDirect\0") }.expect("SQLExecDirect");
    let execute: Symbol<'_, ExecuteFn> =
        unsafe { library.get(b"SQLExecute\0") }.expect("SQLExecute");
    let fetch: Symbol<'_, FetchFn> = unsafe { library.get(b"SQLFetch\0") }.expect("SQLFetch");
    let num_result_cols: Symbol<'_, NumResultColsFn> =
        unsafe { library.get(b"SQLNumResultCols\0") }.expect("SQLNumResultCols");
    let describe_col: Symbol<'_, DescribeColFn> =
        unsafe { library.get(b"SQLDescribeCol\0") }.expect("SQLDescribeCol");
    let row_count: Symbol<'_, RowCountFn> =
        unsafe { library.get(b"SQLRowCount\0") }.expect("SQLRowCount");
    let close_cursor: Symbol<'_, CloseCursorFn> =
        unsafe { library.get(b"SQLCloseCursor\0") }.expect("SQLCloseCursor");
    let bind_col: Symbol<'_, BindColFn> =
        unsafe { library.get(b"SQLBindCol\0") }.expect("SQLBindCol");

    const TWO_COLUMNS: &str = "select customer_id, name from customers order by customer_id";

    // The mock writes a generic `request prepare` line for every prepare frame
    // and, only on success, `prepare <connection_id> <statement_id> <query>`.
    let prepare_frames = || -> usize {
        std::fs::read_to_string(&report)
            .unwrap_or_default()
            .lines()
            .filter(|line| *line == "request prepare")
            .count()
    };
    let last_prepare_text = || -> String {
        std::fs::read_to_string(&report)
            .unwrap_or_default()
            .lines()
            .rfind(|line| line.starts_with("prepare "))
            .and_then(|line| line.splitn(4, ' ').nth(3))
            .unwrap_or_default()
            .to_owned()
    };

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

        // 1. A UTF-16 golden SELECT with SQL_NTS prepares; the report echoes
        // the exact text; the IRD has two columns and no cursor or row count.
        let mut two = wide(TWO_COLUMNS);
        let mut frames = prepare_frames();
        assert_eq!(prepare_w(stmt, two.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(prepare_frames(), frames + 1);
        assert_eq!(last_prepare_text(), TWO_COLUMNS);
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 2);

        let mut name = [0u8; 32];
        let mut name_length: i16 = -1;
        let mut data_type: i16 = 0;
        let mut column_size: usize = 0;
        let mut decimal_digits: i16 = -1;
        let mut nullable: i16 = -1;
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
        assert_eq!(name_length, 4);
        assert_eq!(&name[..4], b"name");
        assert_eq!(data_type, -9);
        assert_eq!(column_size, 64);
        assert_eq!(decimal_digits, 0);
        assert_eq!(nullable, 0);

        let mut row_count_value: isize = 0;
        assert_eq!(row_count(stmt, &mut row_count_value), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );
        assert_eq!(fetch(stmt), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );

        // 2. A prepared non-query reports zero columns and echoes exactly.
        let mut non_query =
            wide("create table row_count_temp (id int not null, name varchar(20) null)");
        assert_eq!(prepare_w(stmt, non_query.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 0);
        assert_eq!(
            last_prepare_text(),
            "create table row_count_temp (id int not null, name varchar(20) null)"
        );

        // 3. TextLength counts SQLWCHAR units: an explicit 8 selects
        // `SELECT 1` and excludes the ignored tail.
        let mut prefixed = wide("SELECT 1 -- ignored");
        assert_eq!(prepare_w(stmt, prefixed.as_mut_ptr(), 8), SQL_SUCCESS);
        assert_eq!(last_prepare_text(), "SELECT 1");

        // 4. SQL_NTS stops at the first NUL unit; trailing units never reach
        // the sidecar.
        let mut nul_stop: Vec<u16> = "select customer_id, name from customers order by customer_id"
            .encode_utf16()
            .collect();
        nul_stop.push(0);
        nul_stop.extend(" where 1 = 0".encode_utf16());
        assert_eq!(prepare_w(stmt, nul_stop.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(last_prepare_text(), TWO_COLUMNS);

        // 5. A non-ASCII query is echoed exactly, proving the decode is
        // lossless.
        let commented = "select customer_id, name from customers order by customer_id -- café";
        let mut commented_wide = wide(commented);
        assert_eq!(
            prepare_w(stmt, commented_wide.as_mut_ptr(), -3),
            SQL_SUCCESS
        );
        assert_eq!(last_prepare_text(), commented);

        // 6. An empty string with SQL_NTS is forwarded, not rejected.
        let mut empty = wide("");
        assert_eq!(prepare_w(stmt, empty.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(last_prepare_text(), "");
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 0);

        // 7. A null pointer is HY009 before the length check; -5 is not HY090.
        frames = prepare_frames();
        assert_eq!(prepare_w(stmt, std::ptr::null_mut(), -5), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY009"
        );
        assert_eq!(prepare_frames(), frames);

        // 8. A non-null text with TextLength 0 is HY090; no frame is sent.
        let mut one = wide("select 1");
        frames = prepare_frames();
        assert_eq!(prepare_w(stmt, one.as_mut_ptr(), 0), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );
        assert_eq!(prepare_frames(), frames);

        // 9. A negative TextLength other than SQL_NTS is HY090.
        frames = prepare_frames();
        assert_eq!(prepare_w(stmt, one.as_mut_ptr(), -5), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );
        assert_eq!(prepare_frames(), frames);

        // 10. Statement text has its own cap: 524,289 units (one above the old
        // 524,288-unit string cap) succeeds and is echoed; a length above
        // MAX_STATEMENT_UNITS is HY000 without reading the buffer.
        let mut long_statement = vec![b' ' as u16; 524_289];
        frames = prepare_frames();
        assert_eq!(
            prepare_w(stmt, long_statement.as_mut_ptr(), 524_289),
            SQL_SUCCESS
        );
        assert_eq!(prepare_frames(), frames + 1);
        assert_eq!(last_prepare_text().len(), 524_289);

        let mut tiny = [b'a' as u16; 8];
        frames = prepare_frames();
        assert_eq!(prepare_w(stmt, tiny.as_mut_ptr(), 33_521_665), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY000"
        );
        assert_eq!(prepare_frames(), frames);

        // 11. A second prepare replaces the first query and IRD (2 -> 1).
        assert_eq!(prepare_w(stmt, two.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 2);
        let mut credit_limit = wide("select credit_limit from customers order by customer_id");
        assert_eq!(prepare_w(stmt, credit_limit.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 1);

        // 12. A column bound before prepare is still written by execute+fetch;
        // the ARD survives.
        let mut bound_stmt: SqlHandle = std::ptr::null_mut();
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut bound_stmt), SQL_SUCCESS);
        let mut bound_value: i32 = 0;
        let mut bound_indicator: isize = 0;
        assert_eq!(
            bind_col(
                bound_stmt,
                1,
                SQL_C_SLONG,
                &mut bound_value as *mut i32 as *mut c_void,
                0,
                &mut bound_indicator,
            ),
            SQL_SUCCESS
        );
        let mut bound_two = wide(TWO_COLUMNS);
        assert_eq!(
            prepare_w(bound_stmt, bound_two.as_mut_ptr(), -3),
            SQL_SUCCESS
        );
        assert_eq!(execute(bound_stmt), SQL_SUCCESS);
        assert_eq!(fetch(bound_stmt), SQL_SUCCESS);
        assert_eq!(bound_value, 1);
        assert_eq!(bound_indicator, 4);
        assert_eq!(free(SQL_HANDLE_STMT, bound_stmt), SQL_SUCCESS);

        // 13. An executed, unfetched or fetched cursor is 24000 before any
        // request; closing the cursor makes the statement preparable.
        let mut two_ansi =
            b"select customer_id, name from customers order by customer_id\0".to_vec();
        assert_eq!(exec_direct(stmt, two_ansi.as_mut_ptr(), -3), SQL_SUCCESS);
        frames = prepare_frames();
        assert_eq!(prepare_w(stmt, two.as_mut_ptr(), -3), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"24000"
        );
        assert_eq!(prepare_frames(), frames);
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(prepare_w(stmt, two.as_mut_ptr(), -3), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"24000"
        );
        assert_eq!(prepare_frames(), frames);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(prepare_w(stmt, two.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(prepare_frames(), frames + 1);

        // 14. A null STMT, a freed STMT, and a statement after SQLDisconnect
        // are invalid handles with no diagnostic.
        assert_eq!(
            prepare_w(std::ptr::null_mut(), two.as_mut_ptr(), -3),
            SQL_INVALID_HANDLE
        );
        let mut freed_stmt: SqlHandle = std::ptr::null_mut();
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut freed_stmt), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_STMT, freed_stmt), SQL_SUCCESS);
        assert_eq!(
            prepare_w(freed_stmt, two.as_mut_ptr(), -3),
            SQL_INVALID_HANDLE
        );
        let mut disconnected_stmt: SqlHandle = std::ptr::null_mut();
        assert_eq!(
            alloc(SQL_HANDLE_STMT, dbc, &mut disconnected_stmt),
            SQL_SUCCESS
        );
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(
            prepare_w(disconnected_stmt, two.as_mut_ptr(), -3),
            SQL_INVALID_HANDLE
        );

        // SQLDisconnect invalidated the live statement handles, so only the
        // connection and environment remain to free.
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);

        // 15. A `prepare-fail` sidecar state maps through handle_operation; the
        // statement is reset to idle before the request. The mock reads the
        // mode at startup, so this needs a second environment.
        env_guard.set("MOCK_SIDECAR_MODE", "prepare-fail");
        let mut fail_env: SqlHandle = std::ptr::null_mut();
        let mut fail_dbc: SqlHandle = std::ptr::null_mut();
        let mut fail_stmt: SqlHandle = std::ptr::null_mut();
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut fail_env),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(fail_env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0,),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, fail_env, &mut fail_dbc), SQL_SUCCESS);
        let mut fail_connect = b"DSN=mock;\0".to_vec();
        assert_eq!(
            driver_connect(
                fail_dbc,
                std::ptr::null_mut(),
                fail_connect.as_mut_ptr(),
                -3,
                connect_output.as_mut_ptr(),
                connect_output.len() as i16,
                &mut connect_output_length,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            alloc(SQL_HANDLE_STMT, fail_dbc, &mut fail_stmt),
            SQL_SUCCESS
        );
        let mut fail_two = wide(TWO_COLUMNS);
        frames = prepare_frames();
        assert_eq!(prepare_w(fail_stmt, fail_two.as_mut_ptr(), -3), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, fail_stmt),
            *b"42S02"
        );
        assert_eq!(prepare_frames(), frames + 1);
        assert_eq!(num_result_cols(fail_stmt, &mut count), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, fail_stmt),
            *b"HY010"
        );
        assert_eq!(free(SQL_HANDLE_STMT, fail_stmt), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, fail_dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, fail_env), SQL_SUCCESS);
    }

    env_guard.remove("MOCK_SIDECAR_MODE");
    env_guard.remove("MOCK_SIDECAR_SQLSTATE");
    env_guard.remove("MOCK_SIDECAR_REPORT");
}

/// `SQLExecute` through the real DLL: the prepared gate, the open-cursor gate,
/// and re-execution after `SQLCloseCursor`.
#[test]
fn execute_through_the_dll() {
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
    let execute: Symbol<'_, ExecuteFn> =
        unsafe { library.get(b"SQLExecute\0") }.expect("SQLExecute");
    let num_result_cols: Symbol<'_, NumResultColsFn> =
        unsafe { library.get(b"SQLNumResultCols\0") }.expect("SQLNumResultCols");
    let close_cursor: Symbol<'_, CloseCursorFn> =
        unsafe { library.get(b"SQLCloseCursor\0") }.expect("SQLCloseCursor");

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

        // Executing before a prepare is a function-sequence error.
        assert_eq!(execute(stmt), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );

        // A prepared SELECT executes and reports its prepared columns.
        let mut select = b"select customer_id, name from customers order by customer_id\0".to_vec();
        assert_eq!(prepare(stmt, select.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(execute(stmt), SQL_SUCCESS);
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 2);

        // A second execute without closing the cursor is 24000; closing it
        // returns the statement to the prepared state.
        assert_eq!(execute(stmt), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"24000"
        );
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(execute(stmt), SQL_SUCCESS);

        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

/// `SQLParamData` / `SQLPutData` through the real DLL: a data-at-execution
/// parameter enters `SQL_NEED_DATA` without a request, reports its bound token,
/// assembles its chunk, and executes once on the final `SQLParamData`.
#[test]
fn data_at_execution_through_the_dll() {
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
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let bind_parameter: Symbol<'_, BindParameterFn> =
        unsafe { library.get(b"SQLBindParameter\0") }.expect("SQLBindParameter");
    let exec_direct: Symbol<'_, ExecDirectFn> =
        unsafe { library.get(b"SQLExecDirect\0") }.expect("SQLExecDirect");
    let param_data: Symbol<'_, ParamDataFn> =
        unsafe { library.get(b"SQLParamData\0") }.expect("SQLParamData");
    let put_data: Symbol<'_, PutDataFn> =
        unsafe { library.get(b"SQLPutData\0") }.expect("SQLPutData");

    let exec_direct_frames = || -> usize {
        std::fs::read_to_string(&report)
            .unwrap_or_default()
            .lines()
            .filter(|line| *line == "request exec_direct")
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
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);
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

        // The bound ParameterValuePtr is an opaque application token, not a
        // readable buffer; the indicator marks the parameter data-at-execution.
        let token = 7usize as *mut c_void;
        let mut indicator: isize = SQL_DATA_AT_EXEC;
        assert_eq!(
            bind_parameter(
                stmt,
                1,
                SQL_PARAM_INPUT,
                SQL_C_CHAR,
                SQL_VARCHAR,
                10,
                0,
                token,
                0,
                &mut indicator,
            ),
            SQL_SUCCESS
        );

        // Entering SQL_NEED_DATA is host-local: no exec_direct frame is sent.
        let mut sql = b"select name from customers where customer_id = ?\0".to_vec();
        let frames = exec_direct_frames();
        assert_eq!(exec_direct(stmt, sql.as_mut_ptr(), -3), SQL_NEED_DATA);
        assert_eq!(exec_direct_frames(), frames);

        let mut reported: *mut c_void = std::ptr::null_mut();
        assert_eq!(param_data(stmt, &mut reported), SQL_NEED_DATA);
        assert_eq!(reported, token);

        let mut chunk = b"1".to_vec();
        assert_eq!(put_data(stmt, chunk.as_mut_ptr().cast(), 1), SQL_SUCCESS);

        // The final SQLParamData assembles the value and executes once.
        let mut reported: *mut c_void = std::ptr::null_mut();
        assert_eq!(param_data(stmt, &mut reported), SQL_SUCCESS);
        assert_eq!(exec_direct_frames(), frames + 1);

        // The data-at-execution state is cleared after execution.
        let mut reported: *mut c_void = std::ptr::null_mut();
        assert_eq!(param_data(stmt, &mut reported), SQL_ERROR);
        assert_eq!(
            &diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            b"HY010"
        );

        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

/// The ODBC 3.8 streamed output slice through the real DLL: kind 8/16 map to
/// the output-capable wire directions, the execute code is
/// `SQL_PARAM_DATA_AVAILABLE` (101), `SQLParamData` reports the bound token,
/// `SQLGetData` reads the streamed parameter, `SQLMoreResults` activates a
/// pending stream after a result set, and the deferred bound output is written
/// only at the final `SQLParamData`.
#[test]
fn streamed_output_parameters_through_the_dll() {
    const SQL_PARAM_INPUT_OUTPUT_STREAM: i16 = 8;
    const SQL_PARAM_OUTPUT: i16 = 4;
    const SQL_PARAM_OUTPUT_STREAM: i16 = 16;
    const SQL_PARAM_DATA_AVAILABLE: i16 = 101;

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
        let exec_direct: Symbol<'_, ExecDirectFn> =
            unsafe { library.get(b"SQLExecDirect\0") }.expect("SQLExecDirect");
        let bind_parameter: Symbol<'_, BindParameterFn> =
            unsafe { library.get(b"SQLBindParameter\0") }.expect("SQLBindParameter");
        let get_data: Symbol<'_, GetDataFn> =
            unsafe { library.get(b"SQLGetData\0") }.expect("SQLGetData");
        let param_data: Symbol<'_, ParamDataFn> =
            unsafe { library.get(b"SQLParamData\0") }.expect("SQLParamData");
        let fetch: Symbol<'_, FetchFn> = unsafe { library.get(b"SQLFetch\0") }.expect("SQLFetch");
        let more_results: Symbol<'_, MoreResultsFn> =
            unsafe { library.get(b"SQLMoreResults\0") }.expect("SQLMoreResults");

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
            let mut connect_text = b"DSN=mock;\0".to_vec();
            let mut connect_output = [0u8; 128];
            let mut connect_output_length: i16 = 0;
            let connect_rc = driver_connect(
                dbc,
                std::ptr::null_mut(),
                connect_text.as_mut_ptr(),
                -3,
                connect_output.as_mut_ptr(),
                connect_output.len() as i16,
                &mut connect_output_length,
                0,
            );
            assert_eq!(
                connect_rc,
                SQL_SUCCESS,
                "connect: {} / {}",
                diag_state(library, SQL_HANDLE_DBC, dbc),
                diag_message(library, SQL_HANDLE_DBC, dbc)
            );
            assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);

            // Set up the mock's echo procedure on a setup statement.
            let mut setup = stmt;
            let mut ddl = b"create procedure dbo.usp_parameter_echo @in int, @out int output as begin set nocount on; set @out = @in + 1; end\0".to_vec();
            assert_eq!(exec_direct(setup, ddl.as_mut_ptr(), -3), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_STMT, setup), SQL_SUCCESS);
            assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut setup), SQL_SUCCESS);

            // 1. Kind 8 NULL input with a streamed token and an ordinary input
            // parameter: SQLExecute is host-local and returns
            // SQL_PARAM_DATA_AVAILABLE.
            let mut call = b"{call usp_parameter_echo(?, ?)}\0".to_vec();
            assert_eq!(
                prepare(setup, call.as_mut_ptr(), -3),
                SQL_SUCCESS,
                "prepare: {}",
                diag_state(library, SQL_HANDLE_STMT, setup)
            );
            let mut token: i32 = 0;
            let token_address = std::ptr::from_mut(&mut token).cast::<c_void>();
            let mut null_indicator: isize = SQL_NULL_DATA;
            assert_eq!(
                bind_parameter(
                    setup,
                    1,
                    SQL_PARAM_INPUT_OUTPUT_STREAM,
                    SQL_C_SLONG,
                    SQL_INTEGER,
                    10,
                    0,
                    token_address,
                    4,
                    &mut null_indicator,
                ),
                SQL_SUCCESS
            );
            let mut input: i32 = 5;
            let mut input_indicator: isize = 4;
            assert_eq!(
                bind_parameter(
                    setup,
                    2,
                    SQL_PARAM_INPUT,
                    SQL_C_SLONG,
                    SQL_INTEGER,
                    10,
                    0,
                    std::ptr::from_mut(&mut input).cast(),
                    4,
                    &mut input_indicator,
                ),
                SQL_SUCCESS
            );
            assert_eq!(
                execute(setup),
                SQL_PARAM_DATA_AVAILABLE,
                "execute: {}",
                diag_state(library, SQL_HANDLE_STMT, setup)
            );
            let mut reported: *mut c_void = std::ptr::null_mut();
            assert_eq!(param_data(setup, &mut reported), SQL_PARAM_DATA_AVAILABLE);
            assert_eq!(reported, token_address);
            let mut value: i32 = 0;
            let mut indicator: isize = 0;
            assert_eq!(
                get_data(
                    setup,
                    1,
                    SQL_C_SLONG,
                    std::ptr::from_mut(&mut value).cast(),
                    4,
                    &mut indicator,
                ),
                SQL_SUCCESS
            );
            assert_eq!((value, indicator), (41, 4));
            let mut sentinel = 0x1234usize as *mut c_void;
            assert_eq!(param_data(setup, &mut sentinel), SQL_SUCCESS);
            assert_eq!(sentinel as usize, 0x1234);
            assert_eq!(more_results(setup), SQL_NO_DATA);
            assert_eq!(free(SQL_HANDLE_STMT, setup), SQL_SUCCESS);

            // 2. A result-set query with a kind-16 stream and a kind-4 bound
            // output: the result set wins at execute, SQLMoreResults activates
            // the stream, the active-phase gate rejects SQLExecDirect, and the
            // final SQLParamData writes the deferred bound output.
            assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);
            let mut token2: i32 = 0;
            let token2_address = std::ptr::from_mut(&mut token2).cast::<c_void>();
            assert_eq!(
                bind_parameter(
                    stmt,
                    1,
                    SQL_PARAM_OUTPUT_STREAM,
                    SQL_C_SLONG,
                    SQL_INTEGER,
                    10,
                    0,
                    token2_address,
                    4,
                    std::ptr::null_mut(),
                ),
                SQL_SUCCESS
            );
            let mut bound_output: i32 = 0;
            let mut bound_indicator: isize = 0;
            assert_eq!(
                bind_parameter(
                    stmt,
                    2,
                    SQL_PARAM_OUTPUT,
                    SQL_C_SLONG,
                    SQL_INTEGER,
                    10,
                    0,
                    std::ptr::from_mut(&mut bound_output).cast(),
                    4,
                    &mut bound_indicator,
                ),
                SQL_SUCCESS
            );
            let mut query = b"select name from customers order by customer_id\0".to_vec();
            assert_eq!(
                exec_direct(stmt, query.as_mut_ptr(), -3),
                SQL_SUCCESS,
                "exec: {}",
                diag_state(library, SQL_HANDLE_STMT, stmt)
            );
            assert_eq!((bound_output, bound_indicator), (0, 0));
            assert_eq!(fetch(stmt), SQL_SUCCESS);
            assert_eq!(more_results(stmt), SQL_PARAM_DATA_AVAILABLE);
            assert_eq!((bound_output, bound_indicator), (0, 0));
            let mut blocked_query = b"select name from customers\0".to_vec();
            assert_eq!(exec_direct(stmt, blocked_query.as_mut_ptr(), -3), SQL_ERROR);
            assert_eq!(diag_state(library, SQL_HANDLE_STMT, stmt), "HY010");
            let mut reported: *mut c_void = std::ptr::null_mut();
            assert_eq!(param_data(stmt, &mut reported), SQL_PARAM_DATA_AVAILABLE);
            assert_eq!(reported, token2_address);
            let mut streamed: i32 = 0;
            let mut indicator: isize = 0;
            assert_eq!(
                get_data(
                    stmt,
                    1,
                    SQL_C_SLONG,
                    std::ptr::from_mut(&mut streamed).cast(),
                    4,
                    &mut indicator,
                ),
                SQL_SUCCESS
            );
            assert_eq!((streamed, indicator), (41, 4));
            let mut sentinel = 0x1234usize as *mut c_void;
            assert_eq!(param_data(stmt, &mut sentinel), SQL_SUCCESS);
            assert_eq!((bound_output, bound_indicator), (42, 4));
            assert_eq!(more_results(stmt), SQL_NO_DATA);
            assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);

            assert_eq!(disconnect(dbc), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
        }
    });
}

/// `SQLSetPos` through the real DLL: the sequence gate and the capability gate
/// of ADR 0010 decision 13. `SQL_POSITION` is host-local, so the default mock
/// answers the no-cursor path before any capability check.
#[test]
fn set_pos_through_the_dll() {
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
        let set_attr: Symbol<'_, SetAttrFn> =
            unsafe { library.get(b"SQLSetStmtAttr\0") }.expect("SQLSetStmtAttr");
        let exec_direct: Symbol<'_, ExecDirectFn> =
            unsafe { library.get(b"SQLExecDirect\0") }.expect("SQLExecDirect");
        let fetch: Symbol<'_, FetchFn> = unsafe { library.get(b"SQLFetch\0") }.expect("SQLFetch");
        let set_pos: Symbol<'_, SetPosFn> =
            unsafe { library.get(b"SQLSetPos\0") }.expect("SQLSetPos");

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

            // 1. No open cursor: HY010 before the operation is examined.
            assert_eq!(set_pos(stmt, 1, 0, 0), SQL_ERROR);
            assert_eq!(diag_state(library, SQL_HANDLE_STMT, stmt), "HY010");

            // 2. A positioned static cursor, without the sidecar capability:
            // the refresh is HYC00 after the row checks pass.
            assert_eq!(
                set_attr(
                    stmt,
                    SQL_ATTR_CURSOR_TYPE,
                    SQL_CURSOR_STATIC as *mut c_void,
                    0,
                ),
                SQL_SUCCESS
            );
            let mut query = b"select customer_id from customers order by customer_id\0".to_vec();
            assert_eq!(exec_direct(stmt, query.as_mut_ptr(), -3), SQL_SUCCESS);
            assert_eq!(fetch(stmt), SQL_SUCCESS);
            assert_eq!(set_pos(stmt, 1, 1, 0), SQL_ERROR);
            assert_eq!(diag_state(library, SQL_HANDLE_STMT, stmt), "HYC00");

            assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
            assert_eq!(disconnect(dbc), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
        }
    });
}

/// `SQLSetPos` takes a 64-bit `SQLSETPOSIROW`: a row number above 16 bits is
/// out of range (`HY107`) instead of truncating to row 1.
#[test]
fn set_pos_row_number_is_64_bit_and_out_of_range_is_hy107() {
    with_mock_env("set-pos", &[], |library| {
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
        let set_attr: Symbol<'_, SetAttrFn> =
            unsafe { library.get(b"SQLSetStmtAttr\0") }.expect("SQLSetStmtAttr");
        let exec_direct: Symbol<'_, ExecDirectFn> =
            unsafe { library.get(b"SQLExecDirect\0") }.expect("SQLExecDirect");
        let fetch_scroll: Symbol<'_, FetchScrollFn> =
            unsafe { library.get(b"SQLFetchScroll\0") }.expect("SQLFetchScroll");
        let set_pos: Symbol<'_, SetPosFn> =
            unsafe { library.get(b"SQLSetPos\0") }.expect("SQLSetPos");

        let mut env: SqlHandle = std::ptr::null_mut();
        let mut dbc: SqlHandle = std::ptr::null_mut();
        let mut stmt: SqlHandle = std::ptr::null_mut();
        let mut statuses = vec![SQL_ROW_NOROW; 65_535];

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
                set_attr(
                    stmt,
                    SQL_ATTR_CURSOR_TYPE,
                    SQL_CURSOR_STATIC as *mut c_void,
                    0
                ),
                SQL_SUCCESS
            );
            assert_eq!(
                set_attr(
                    stmt,
                    SQL_ATTR_CONCURRENCY,
                    SQL_CONCUR_LOCK as *mut c_void,
                    0
                ),
                SQL_SUCCESS
            );
            assert_eq!(
                set_attr(stmt, SQL_ATTR_ROW_ARRAY_SIZE, 65_535usize as *mut c_void, 0),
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
            let mut query = b"select customer_id from customers order by customer_id\0".to_vec();
            assert_eq!(exec_direct(stmt, query.as_mut_ptr(), -3), SQL_SUCCESS);
            assert_eq!(fetch_scroll(stmt, SQL_FETCH_NEXT, 0), SQL_SUCCESS);
            assert_eq!(statuses[0], SQL_ROW_SUCCESS);

            // 0x1_0001 truncates to row 1 in a 16-bit ABI; here it is out of
            // range of the 65,535-row rowset.
            assert_eq!(
                set_pos(stmt, 0x1_0001usize, SQL_DELETE, SQL_LOCK_NO_CHANGE),
                SQL_ERROR
            );
            assert_eq!(diag_state(library, SQL_HANDLE_STMT, stmt), "HY107");
            assert_eq!(statuses[0], SQL_ROW_SUCCESS);

            // Positive control: row 1 is in range and the delete marks it.
            assert_eq!(
                set_pos(stmt, 1usize, SQL_DELETE, SQL_LOCK_NO_CHANGE),
                SQL_SUCCESS
            );
            assert_eq!(statuses[0], SQL_ROW_DELETED);

            assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
            assert_eq!(disconnect(dbc), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
        }
    });
}

// ---- Static cursor self-update detection, SQLGetInfo, and locks ------------

const SQL_ROW_UPDATES_INFO: u16 = 11;
const SQL_SCROLL_CONCURRENCY_INFO: u16 = 43;
const SQL_STATIC_SENSITIVITY_INFO: u16 = 83;
const SQL_STATIC_CURSOR_ATTRIBUTES1_INFO: u16 = 167;
const SQL_STATIC_CURSOR_ATTRIBUTES2_INFO: u16 = 168;

/// Allocate an ODBC 3 environment, a connected DBC, and a statement through
/// the real DLL.
fn dll_open_statement(library: &Library) -> (SqlHandle, SqlHandle, SqlHandle) {
    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    // SAFETY: the driver owns what it allocates; handles are freed by
    // `dll_close_statement`.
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
    (env, dbc, stmt)
}

fn dll_close_statement(library: &Library, env: SqlHandle, dbc: SqlHandle, stmt: SqlHandle) {
    // SAFETY: the handles are live and are freed exactly once.
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let disconnect: Symbol<'_, DisconnectFn> =
        unsafe { library.get(b"SQLDisconnect\0") }.expect("SQLDisconnect");
    assert_eq!(unsafe { free(SQL_HANDLE_STMT, stmt) }, SQL_SUCCESS);
    let disconnected = unsafe { disconnect(dbc) };
    assert!(
        disconnected == SQL_SUCCESS || disconnected == SQL_SUCCESS_WITH_INFO,
        "SQLDisconnect returned {disconnected}"
    );
    assert_eq!(unsafe { free(SQL_HANDLE_DBC, dbc) }, SQL_SUCCESS);
    assert_eq!(unsafe { free(SQL_HANDLE_ENV, env) }, SQL_SUCCESS);
}

fn dll_get_info_u32(library: &Library, dbc: SqlHandle, info_type: u16) -> u32 {
    // SAFETY: symbol resolved with the driver's SQLGetInfo ABI.
    let get_info: Symbol<'_, GetInfoFn> =
        unsafe { library.get(b"SQLGetInfo\0") }.expect("SQLGetInfo");
    let mut value: u32 = 0;
    let mut length: i16 = 0;
    // SAFETY: `value` is a writable 4-byte SQLUINTEGER and the handle is live.
    let return_code = unsafe {
        get_info(
            dbc,
            info_type,
            std::ptr::from_mut(&mut value).cast(),
            4,
            &mut length,
        )
    };
    assert_eq!(return_code, SQL_SUCCESS, "SQLGetInfo {info_type}");
    value
}

fn dll_get_info_text(library: &Library, dbc: SqlHandle, info_type: u16) -> String {
    // SAFETY: symbol resolved with the driver's SQLGetInfo ABI.
    let get_info: Symbol<'_, GetInfoFn> =
        unsafe { library.get(b"SQLGetInfo\0") }.expect("SQLGetInfo");
    let mut buffer = [0u8; 8];
    let mut length: i16 = 0;
    // SAFETY: `buffer` is writable and the handle is live.
    let return_code = unsafe {
        get_info(
            dbc,
            info_type,
            buffer.as_mut_ptr().cast(),
            buffer.len() as i16,
            &mut length,
        )
    };
    assert_eq!(return_code, SQL_SUCCESS, "SQLGetInfo {info_type}");
    assert!(length >= 0 && (length as usize) < buffer.len());
    String::from_utf8(buffer[..length as usize].to_vec()).expect("ANSI text")
}

/// `SQLGetInfo` cursor capabilities through the real DLL: the standard masks,
/// the static sensitivity, and `SQL_ROW_UPDATES` per sidecar capability.
#[test]
fn get_info_static_cursor_capabilities_through_the_dll() {
    struct Case {
        mode: &'static str,
        attributes1: u32,
        attributes2: u32,
        row_updates: &'static str,
        sensitivity: u32,
        concurrency: u32,
    }
    let cases = [
        Case {
            mode: "",
            attributes1: 0x020F,
            attributes2: 0x2881,
            row_updates: "N",
            sensitivity: 0,
            concurrency: 1,
        },
        Case {
            mode: "set-pos",
            attributes1: 0x1FCF,
            attributes2: 0x28E3,
            row_updates: "Y",
            sensitivity: 0x6,
            concurrency: 3,
        },
        Case {
            mode: "bulk",
            attributes1: 0xF1FCF,
            attributes2: 0x28E3,
            row_updates: "Y",
            sensitivity: 0x6,
            concurrency: 3,
        },
        Case {
            mode: "no-static-cursor",
            attributes1: 0,
            attributes2: 0,
            row_updates: "N",
            sensitivity: 0,
            concurrency: 1,
        },
    ];
    for case in cases {
        with_mock_env(case.mode, &[], |library| {
            let (env, dbc, stmt) = dll_open_statement(library);
            assert_eq!(
                dll_get_info_u32(library, dbc, SQL_STATIC_CURSOR_ATTRIBUTES1_INFO),
                case.attributes1,
                "SQL_STATIC_CURSOR_ATTRIBUTES1 in mode {:?}",
                case.mode
            );
            assert_eq!(
                dll_get_info_u32(library, dbc, SQL_STATIC_CURSOR_ATTRIBUTES2_INFO),
                case.attributes2,
                "SQL_STATIC_CURSOR_ATTRIBUTES2 in mode {:?}",
                case.mode
            );
            assert_eq!(
                dll_get_info_text(library, dbc, SQL_ROW_UPDATES_INFO),
                case.row_updates,
                "SQL_ROW_UPDATES in mode {:?}",
                case.mode
            );
            assert_eq!(
                dll_get_info_u32(library, dbc, SQL_STATIC_SENSITIVITY_INFO),
                case.sensitivity,
                "SQL_STATIC_SENSITIVITY in mode {:?}",
                case.mode
            );
            assert_eq!(
                dll_get_info_u32(library, dbc, SQL_SCROLL_CONCURRENCY_INFO),
                case.concurrency,
                "SQL_SCROLL_CONCURRENCY in mode {:?}",
                case.mode
            );
            dll_close_statement(library, env, dbc, stmt);
        });
    }
}

/// `SQLSetPos` row locks and static self-update detection through the real
/// DLL: POSITION + lock crosses the wire, UPDATE/REFRESH/DELETE keep their
/// lock semantics, and a fetch reports the cursor's own changes.
#[test]
fn set_pos_lock_and_static_self_update_through_the_dll() {
    let temp = tempfile::tempdir().expect("tempdir");
    let report = temp.path().join("report.log");
    let report_text = report.to_str().expect("report path").to_owned();
    with_mock_env(
        "set-pos",
        &[("MOCK_SIDECAR_REPORT", report_text.as_str())],
        |library| {
            // SAFETY: symbols resolved with the signatures the driver exports.
            let set_attr: Symbol<'_, SetAttrFn> =
                unsafe { library.get(b"SQLSetStmtAttr\0") }.expect("SQLSetStmtAttr");
            let bind_col: Symbol<'_, BindColFn> =
                unsafe { library.get(b"SQLBindCol\0") }.expect("SQLBindCol");
            let exec_direct: Symbol<'_, ExecDirectFn> =
                unsafe { library.get(b"SQLExecDirect\0") }.expect("SQLExecDirect");
            let fetch_scroll: Symbol<'_, FetchScrollFn> =
                unsafe { library.get(b"SQLFetchScroll\0") }.expect("SQLFetchScroll");
            let set_pos: Symbol<'_, SetPosFn> =
                unsafe { library.get(b"SQLSetPos\0") }.expect("SQLSetPos");

            let (env, dbc, stmt) = dll_open_statement(library);
            let mut data = [0i32; 2];
            let mut indicators = [0isize; 2];
            let mut statuses = [SQL_ROW_NOROW; 2];
            // SAFETY: every buffer outlives the calls that read and write it.
            unsafe {
                assert_eq!(
                    set_attr(
                        stmt,
                        SQL_ATTR_CURSOR_TYPE,
                        SQL_CURSOR_STATIC as *mut c_void,
                        0
                    ),
                    SQL_SUCCESS
                );
                assert_eq!(
                    set_attr(
                        stmt,
                        SQL_ATTR_CONCURRENCY,
                        SQL_CONCUR_LOCK as *mut c_void,
                        0
                    ),
                    SQL_SUCCESS
                );
                assert_eq!(
                    set_attr(stmt, SQL_ATTR_ROW_ARRAY_SIZE, 2usize as *mut c_void, 0),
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
                let mut query =
                    b"select customer_id from customers order by customer_id\0".to_vec();
                assert_eq!(exec_direct(stmt, query.as_mut_ptr(), -3), SQL_SUCCESS);
                assert_eq!(fetch_scroll(stmt, SQL_FETCH_FIRST, 0), SQL_SUCCESS);
                assert_eq!(data, [1, 2]);
                assert_eq!(statuses, [SQL_ROW_SUCCESS, SQL_ROW_SUCCESS]);

                // Own positioned UPDATE: the status array reports it, and a
                // later fetch writes the current cells with SQL_ROW_UPDATED.
                // That fetch consumes the updated mark.
                data[1] = 42;
                indicators[1] = 4;
                // The DLL reads the indicator through the bound pointer.
                let _ = indicators[1];
                assert_eq!(
                    set_pos(stmt, 2, SQL_UPDATE, SQL_LOCK_NO_CHANGE),
                    SQL_SUCCESS
                );
                assert_eq!(statuses, [SQL_ROW_SUCCESS, SQL_ROW_UPDATED]);
                assert_eq!(fetch_scroll(stmt, SQL_FETCH_ABSOLUTE, 1), SQL_SUCCESS);
                assert_eq!(statuses, [SQL_ROW_SUCCESS, SQL_ROW_UPDATED]);
                assert_eq!(data, [1, 42]);

                // POSITION + EXCLUSIVE crosses the wire and leaves the status
                // array untouched (still the fetch's [SUCCESS, UPDATED]);
                // UNLOCK clears the lock.
                assert_eq!(
                    set_pos(stmt, 2, SQL_POSITION, SQL_LOCK_EXCLUSIVE),
                    SQL_SUCCESS
                );
                assert_eq!(statuses, [SQL_ROW_SUCCESS, SQL_ROW_UPDATED]);
                assert!(
                    std::fs::read_to_string(&report)
                        .unwrap_or_default()
                        .contains("set_pos_state row=2 locked=true deleted=false")
                );
                assert_eq!(set_pos(stmt, 2, SQL_POSITION, SQL_LOCK_UNLOCK), SQL_SUCCESS);
                assert_eq!(statuses, [SQL_ROW_SUCCESS, SQL_ROW_UPDATED]);
                assert!(
                    std::fs::read_to_string(&report)
                        .unwrap_or_default()
                        .contains("set_pos_state row=2 locked=false deleted=false")
                );

                // DELETE row 1: only element 1 is rewritten, so element 2 keeps
                // the stale SQL_ROW_UPDATED from the fetch. The later fetch
                // reports [DELETED, SUCCESS] (row 2's mark was consumed) and
                // leaves row 1's bound buffer untouched.
                assert_eq!(
                    set_pos(stmt, 1, SQL_DELETE, SQL_LOCK_NO_CHANGE),
                    SQL_SUCCESS
                );
                assert_eq!(statuses, [SQL_ROW_DELETED, SQL_ROW_UPDATED]);
                data = [777, 777];
                assert_eq!(fetch_scroll(stmt, SQL_FETCH_ABSOLUTE, 1), SQL_SUCCESS);
                assert_eq!(statuses, [SQL_ROW_DELETED, SQL_ROW_SUCCESS]);
                assert_eq!(data, [777, 42]);

                // An unknown LockType is HY092.
                assert_eq!(set_pos(stmt, 2, SQL_POSITION, 99), SQL_ERROR);
                assert_eq!(diag_state(library, SQL_HANDLE_STMT, stmt), "HY092");
            }
            dll_close_statement(library, env, dbc, stmt);
        },
    );
}

/// Without `supports_set_pos`, every non-NO_CHANGE LockType is HYC00 and no
/// `set_pos` request is sent.
#[test]
fn set_pos_lock_without_capability_is_hyc00_through_the_dll() {
    let temp = tempfile::tempdir().expect("tempdir");
    let report = temp.path().join("report.log");
    let report_text = report.to_str().expect("report path").to_owned();
    with_mock_env(
        "",
        &[("MOCK_SIDECAR_REPORT", report_text.as_str())],
        |library| {
            // SAFETY: symbols resolved with the signatures the driver exports.
            let set_attr: Symbol<'_, SetAttrFn> =
                unsafe { library.get(b"SQLSetStmtAttr\0") }.expect("SQLSetStmtAttr");
            let exec_direct: Symbol<'_, ExecDirectFn> =
                unsafe { library.get(b"SQLExecDirect\0") }.expect("SQLExecDirect");
            let fetch: Symbol<'_, FetchFn> =
                unsafe { library.get(b"SQLFetch\0") }.expect("SQLFetch");
            let set_pos: Symbol<'_, SetPosFn> =
                unsafe { library.get(b"SQLSetPos\0") }.expect("SQLSetPos");

            let (env, dbc, stmt) = dll_open_statement(library);
            // SAFETY: the handle is live and the query buffer outlives the call.
            unsafe {
                assert_eq!(
                    set_attr(
                        stmt,
                        SQL_ATTR_CURSOR_TYPE,
                        SQL_CURSOR_STATIC as *mut c_void,
                        0
                    ),
                    SQL_SUCCESS
                );
                let mut query =
                    b"select customer_id from customers order by customer_id\0".to_vec();
                assert_eq!(exec_direct(stmt, query.as_mut_ptr(), -3), SQL_SUCCESS);
                assert_eq!(fetch(stmt), SQL_SUCCESS);

                assert_eq!(
                    set_pos(stmt, 1, SQL_POSITION, SQL_LOCK_EXCLUSIVE),
                    SQL_ERROR
                );
                assert_eq!(diag_state(library, SQL_HANDLE_STMT, stmt), "HYC00");
                assert_eq!(set_pos(stmt, 1, SQL_POSITION, SQL_LOCK_UNLOCK), SQL_ERROR);
                assert_eq!(diag_state(library, SQL_HANDLE_STMT, stmt), "HYC00");
                // SQL_POSITION without a lock change stays host-local.
                assert_eq!(
                    set_pos(stmt, 1, SQL_POSITION, SQL_LOCK_NO_CHANGE),
                    SQL_SUCCESS
                );
                assert_eq!(reported_lines(&report, "set_pos "), 0);
            }
            dll_close_statement(library, env, dbc, stmt);
        },
    );
}

/// Multirow `SQLSetPos` row locks through the real DLL: a non-`NO_CHANGE`
/// lock is `HYC00` before any `bulk` request; `NO_CHANGE` is unchanged.
#[test]
fn set_pos_multirow_locks_are_hyc00_through_the_dll() {
    let temp = tempfile::tempdir().expect("tempdir");
    let report = temp.path().join("report.log");
    let report_text = report.to_str().expect("report path").to_owned();
    with_mock_env(
        "bulk",
        &[("MOCK_SIDECAR_REPORT", report_text.as_str())],
        |library| {
            // SAFETY: symbols resolved with the signatures the driver exports.
            let set_attr: Symbol<'_, SetAttrFn> =
                unsafe { library.get(b"SQLSetStmtAttr\0") }.expect("SQLSetStmtAttr");
            let bind_col: Symbol<'_, BindColFn> =
                unsafe { library.get(b"SQLBindCol\0") }.expect("SQLBindCol");
            let exec_direct: Symbol<'_, ExecDirectFn> =
                unsafe { library.get(b"SQLExecDirect\0") }.expect("SQLExecDirect");
            let fetch_scroll: Symbol<'_, FetchScrollFn> =
                unsafe { library.get(b"SQLFetchScroll\0") }.expect("SQLFetchScroll");
            let set_pos: Symbol<'_, SetPosFn> =
                unsafe { library.get(b"SQLSetPos\0") }.expect("SQLSetPos");

            let (env, dbc, stmt) = dll_open_statement(library);
            let mut data = [0i32; 2];
            let mut indicators = [0isize; 2];
            let mut statuses = [SQL_ROW_NOROW; 2];
            // SAFETY: every buffer outlives the calls that read and write it.
            unsafe {
                assert_eq!(
                    set_attr(
                        stmt,
                        SQL_ATTR_CURSOR_TYPE,
                        SQL_CURSOR_STATIC as *mut c_void,
                        0
                    ),
                    SQL_SUCCESS
                );
                assert_eq!(
                    set_attr(
                        stmt,
                        SQL_ATTR_CONCURRENCY,
                        SQL_CONCUR_LOCK as *mut c_void,
                        0
                    ),
                    SQL_SUCCESS
                );
                assert_eq!(
                    set_attr(stmt, SQL_ATTR_ROW_ARRAY_SIZE, 2usize as *mut c_void, 0),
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
                let mut query =
                    b"select customer_id from customers order by customer_id\0".to_vec();
                assert_eq!(exec_direct(stmt, query.as_mut_ptr(), -3), SQL_SUCCESS);
                assert_eq!(fetch_scroll(stmt, SQL_FETCH_FIRST, 0), SQL_SUCCESS);
                assert_eq!(statuses, [SQL_ROW_SUCCESS, SQL_ROW_SUCCESS]);

                for (operation, lock_type) in [
                    (SQL_REFRESH, SQL_LOCK_EXCLUSIVE),
                    (SQL_REFRESH, SQL_LOCK_UNLOCK),
                    (SQL_UPDATE, SQL_LOCK_EXCLUSIVE),
                    (SQL_DELETE, SQL_LOCK_UNLOCK),
                ] {
                    assert_eq!(set_pos(stmt, 0, operation, lock_type), SQL_ERROR);
                    assert_eq!(diag_state(library, SQL_HANDLE_STMT, stmt), "HYC00");
                    assert_eq!(reported_lines(&report, "request bulk"), 0);
                    assert_eq!(statuses, [SQL_ROW_SUCCESS, SQL_ROW_SUCCESS]);
                }

                assert_eq!(
                    set_pos(stmt, 0, SQL_REFRESH, SQL_LOCK_NO_CHANGE),
                    SQL_SUCCESS
                );
                assert_eq!(reported_lines(&report, "request bulk"), 1);
                assert_eq!(statuses, [SQL_ROW_SUCCESS, SQL_ROW_SUCCESS]);
            }
            dll_close_statement(library, env, dbc, stmt);
        },
    );
}

/// A lock-carrying `SQL_POSITION` on a row in the snapshot but outside the
/// buffered rowset through the real DLL: `HY109` before any `set_pos` request,
/// status element `SQL_ROW_ERROR`; a buffered row's lock succeeds.
#[test]
fn set_pos_position_with_lock_on_unbuffered_row_is_hy109_through_the_dll() {
    let temp = tempfile::tempdir().expect("tempdir");
    let report = temp.path().join("report.log");
    let report_text = report.to_str().expect("report path").to_owned();
    with_mock_env(
        "set-pos",
        &[("MOCK_SIDECAR_REPORT", report_text.as_str())],
        |library| {
            // SAFETY: symbols resolved with the signatures the driver exports.
            let set_attr: Symbol<'_, SetAttrFn> =
                unsafe { library.get(b"SQLSetStmtAttr\0") }.expect("SQLSetStmtAttr");
            let bind_col: Symbol<'_, BindColFn> =
                unsafe { library.get(b"SQLBindCol\0") }.expect("SQLBindCol");
            let exec_direct: Symbol<'_, ExecDirectFn> =
                unsafe { library.get(b"SQLExecDirect\0") }.expect("SQLExecDirect");
            let fetch_scroll: Symbol<'_, FetchScrollFn> =
                unsafe { library.get(b"SQLFetchScroll\0") }.expect("SQLFetchScroll");
            let set_pos: Symbol<'_, SetPosFn> =
                unsafe { library.get(b"SQLSetPos\0") }.expect("SQLSetPos");

            let (env, dbc, stmt) = dll_open_statement(library);
            let mut data = vec![0i32; 600];
            let mut indicators = vec![0isize; 600];
            let mut statuses = vec![SQL_ROW_NOROW; 600];
            // SAFETY: every buffer outlives the calls that read and write it.
            unsafe {
                assert_eq!(
                    set_attr(
                        stmt,
                        SQL_ATTR_CURSOR_TYPE,
                        SQL_CURSOR_STATIC as *mut c_void,
                        0
                    ),
                    SQL_SUCCESS
                );
                assert_eq!(
                    set_attr(
                        stmt,
                        SQL_ATTR_CONCURRENCY,
                        SQL_CONCUR_LOCK as *mut c_void,
                        0
                    ),
                    SQL_SUCCESS
                );
                assert_eq!(
                    set_attr(stmt, SQL_ATTR_ROW_ARRAY_SIZE, 600usize as *mut c_void, 0),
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
                let mut query = b"select n from many_rows\0".to_vec();
                assert_eq!(exec_direct(stmt, query.as_mut_ptr(), -3), SQL_SUCCESS);
                assert_eq!(fetch_scroll(stmt, SQL_FETCH_NEXT, 0), SQL_SUCCESS);
                assert_eq!(data[0], 1);
                assert_eq!(data[1], 2);
                assert_eq!(data[599], 600);
                assert_eq!(statuses[0], SQL_ROW_SUCCESS);
                assert_eq!(statuses[1], SQL_ROW_SUCCESS);
                assert_eq!(statuses[500], SQL_ROW_SUCCESS);

                assert_eq!(
                    set_pos(stmt, 2, SQL_POSITION, SQL_LOCK_EXCLUSIVE),
                    SQL_ERROR
                );
                assert_eq!(diag_state(library, SQL_HANDLE_STMT, stmt), "HY109");
                assert_eq!(statuses[1], SQL_ROW_ERROR);
                assert_eq!(statuses[500], SQL_ROW_SUCCESS);
                assert_eq!(reported_lines(&report, "set_pos"), 0);

                assert_eq!(
                    set_pos(stmt, 501, SQL_POSITION, SQL_LOCK_EXCLUSIVE),
                    SQL_SUCCESS
                );
                assert_eq!(
                    reported_lines(&report, "set_pos row=501 operation=1 lock_type=1"),
                    1
                );
                assert_eq!(
                    reported_lines(&report, "set_pos_state row=501 locked=true deleted=false"),
                    1
                );
                assert_eq!(statuses[1], SQL_ROW_ERROR);
                assert_eq!(statuses[500], SQL_ROW_SUCCESS);
            }
            dll_close_statement(library, env, dbc, stmt);
        },
    );
}

/// Cross-page `SQLSetPos(SQL_UPDATE)` follow-up REFRESH failure through the
/// real DLL: SQL_ERROR with status element `SQL_ROW_ERROR` and the branch's
/// SQLSTATE.
fn cross_page_failure_through_dll(extra: &[(&'static str, &str)], expected_state: &str) {
    let temp = tempfile::tempdir().expect("tempdir");
    let report = temp.path().join("report.log");
    let report_text = report.to_str().expect("report path").to_owned();
    let mut env_extra: Vec<(&'static str, &str)> =
        vec![("MOCK_SIDECAR_REPORT", report_text.as_str())];
    env_extra.extend_from_slice(extra);
    with_mock_env("set-pos", &env_extra, |library| {
        // SAFETY: symbols resolved with the signatures the driver exports.
        let set_attr: Symbol<'_, SetAttrFn> =
            unsafe { library.get(b"SQLSetStmtAttr\0") }.expect("SQLSetStmtAttr");
        let bind_col: Symbol<'_, BindColFn> =
            unsafe { library.get(b"SQLBindCol\0") }.expect("SQLBindCol");
        let exec_direct: Symbol<'_, ExecDirectFn> =
            unsafe { library.get(b"SQLExecDirect\0") }.expect("SQLExecDirect");
        let fetch_scroll: Symbol<'_, FetchScrollFn> =
            unsafe { library.get(b"SQLFetchScroll\0") }.expect("SQLFetchScroll");
        let set_pos: Symbol<'_, SetPosFn> =
            unsafe { library.get(b"SQLSetPos\0") }.expect("SQLSetPos");

        let (env, dbc, stmt) = dll_open_statement(library);
        let mut data = vec![0i32; 600];
        let mut indicators = vec![0isize; 600];
        let mut statuses = vec![SQL_ROW_NOROW; 600];
        // SAFETY: every buffer outlives the calls that read and write it.
        unsafe {
            assert_eq!(
                set_attr(
                    stmt,
                    SQL_ATTR_CURSOR_TYPE,
                    SQL_CURSOR_STATIC as *mut c_void,
                    0
                ),
                SQL_SUCCESS
            );
            assert_eq!(
                set_attr(
                    stmt,
                    SQL_ATTR_CONCURRENCY,
                    SQL_CONCUR_LOCK as *mut c_void,
                    0
                ),
                SQL_SUCCESS
            );
            assert_eq!(
                set_attr(stmt, SQL_ATTR_ROW_ARRAY_SIZE, 600usize as *mut c_void, 0),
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
            let mut query = b"select n from many_rows\0".to_vec();
            assert_eq!(exec_direct(stmt, query.as_mut_ptr(), -3), SQL_SUCCESS);
            assert_eq!(fetch_scroll(stmt, SQL_FETCH_NEXT, 0), SQL_SUCCESS);
            assert_eq!(data[0], 1);
            assert_eq!(data[1], 2);
            assert_eq!(data[599], 600);
            if expected_state == "HYT00" {
                assert_eq!(
                    set_attr(
                        stmt,
                        SQL_ATTR_QUERY_TIMEOUT,
                        std::ptr::dangling_mut::<c_void>(),
                        0,
                    ),
                    SQL_SUCCESS
                );
            }
            data[1] = 42;
            indicators[1] = 4;
            assert_eq!(set_pos(stmt, 2, SQL_UPDATE, SQL_LOCK_NO_CHANGE), SQL_ERROR);
            assert_eq!(statuses[0], SQL_ROW_SUCCESS);
            assert_eq!(statuses[1], SQL_ROW_ERROR);
            assert_eq!(
                diag_state(library, SQL_HANDLE_STMT, stmt),
                expected_state,
                "SQLSTATE for {expected_state}"
            );
        }
        let report_text = std::fs::read_to_string(&report).unwrap_or_default();
        assert!(
            report_text.contains("set_pos row=2 operation=3 lock_type=0"),
            "the UPDATE request was not sent: {report_text}"
        );
        if expected_state != "08S01" {
            assert!(
                report_text.contains("set_pos row=2 operation=2 lock_type=0"),
                "the follow-up REFRESH request was not sent: {report_text}"
            );
        }
        dll_close_statement(library, env, dbc, stmt);
    });
}

#[test]
fn set_pos_cross_page_follow_up_empty_page_is_hy000_through_the_dll() {
    cross_page_failure_through_dll(
        &[("MOCK_SIDECAR_SET_POS_REFRESH_FAIL", "empty-page")],
        "HY000",
    );
}

#[test]
fn set_pos_cross_page_follow_up_no_data_is_hy109_through_the_dll() {
    cross_page_failure_through_dll(&[("MOCK_SIDECAR_SET_POS_REFRESH_FAIL", "no-data")], "HY109");
}

#[test]
fn set_pos_cross_page_follow_up_error_is_mapped_through_the_dll() {
    cross_page_failure_through_dll(
        &[
            ("MOCK_SIDECAR_SET_POS_REFRESH_FAIL", "error"),
            ("MOCK_SIDECAR_SQLSTATE", "40001"),
            ("MOCK_SIDECAR_MESSAGE", "set_pos refresh failed"),
        ],
        "40001",
    );
}

#[test]
fn set_pos_cross_page_follow_up_unexpected_reply_is_hy000_through_the_dll() {
    cross_page_failure_through_dll(
        &[("MOCK_SIDECAR_SET_POS_REFRESH_FAIL", "unexpected")],
        "HY000",
    );
}

#[test]
fn set_pos_cross_page_follow_up_cursor_closed_is_hy010_through_the_dll() {
    cross_page_failure_through_dll(
        &[("MOCK_SIDECAR_SET_POS_REFRESH_FAIL", "cursor-closed")],
        "HY010",
    );
}

#[test]
fn set_pos_cross_page_follow_up_transport_is_08s01_through_the_dll() {
    cross_page_failure_through_dll(
        &[("MOCK_SIDECAR_SET_POS_REFRESH_FAIL", "transport")],
        "08S01",
    );
}

#[test]
fn set_pos_cross_page_follow_up_timeout_is_hyt00_through_the_dll() {
    cross_page_failure_through_dll(&[("MOCK_SIDECAR_SET_POS_REFRESH_FAIL", "hang")], "HYT00");
}

/// The number of report lines that start with `prefix`.
fn reported_lines(report: &Path, prefix: &str) -> usize {
    std::fs::read_to_string(report)
        .unwrap_or_default()
        .lines()
        .filter(|line| line.starts_with(prefix))
        .count()
}

/// The trailing query field of the last report line that starts with `prefix`,
/// after `leading_fields` space-separated leading fields.
fn reported_query(report: &Path, prefix: &str, leading_fields: usize) -> Option<String> {
    std::fs::read_to_string(report)
        .ok()?
        .lines()
        .rfind(|line| line.starts_with(prefix))
        .and_then(|line| line.splitn(leading_fields + 1, ' ').nth(leading_fields))
        .map(str::to_owned)
}

/// `SQLExecDirect` normalizes an ODBC escape before the wire.
#[test]
fn exec_direct_normalizes_before_the_wire() {
    let temp = tempfile::tempdir().expect("tempdir");
    let report = temp.path().join("report.log");
    let report_text = report.to_str().expect("report path").to_owned();

    with_mock_env(
        "",
        &[("MOCK_SIDECAR_REPORT", report_text.as_str())],
        |library| {
            let handles = alloc_pair(library);
            assert_eq!(sql_connect(library, handles.dbc, "", ""), SQL_SUCCESS);

            let alloc: Symbol<'_, AllocHandleFn> =
                unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
            let free: Symbol<'_, FreeHandleFn> =
                unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
            let exec_direct: Symbol<'_, ExecDirectFn> =
                unsafe { library.get(b"SQLExecDirect\0") }.expect("SQLExecDirect");

            let mut stmt: SqlHandle = std::ptr::null_mut();
            // SAFETY: the connection is live and the buffers outlive the calls.
            unsafe {
                assert_eq!(alloc(SQL_HANDLE_STMT, handles.dbc, &mut stmt), SQL_SUCCESS);
                let mut sql =
                    b"select name from customers where 1 = 0 and {fn UCASE('a')} = 'A'\0".to_vec();
                assert_eq!(exec_direct(stmt, sql.as_mut_ptr(), -3), SQL_SUCCESS);
                assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
            }

            assert_eq!(
                reported_query(&report, "exec_direct ", 5).as_deref(),
                Some("select name from customers where 1 = 0 and UCASE('a') = 'A'")
            );
            free_pair(library, &handles);
        },
    );
}

/// `SQLExecDirectW` normalizes an ODBC escape before the wire.
#[test]
fn exec_direct_w_normalizes_before_the_wire() {
    let temp = tempfile::tempdir().expect("tempdir");
    let report = temp.path().join("report.log");
    let report_text = report.to_str().expect("report path").to_owned();

    with_mock_env(
        "",
        &[("MOCK_SIDECAR_REPORT", report_text.as_str())],
        |library| {
            let handles = alloc_pair(library);
            assert_eq!(sql_connect(library, handles.dbc, "", ""), SQL_SUCCESS);

            let alloc: Symbol<'_, AllocHandleFn> =
                unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
            let free: Symbol<'_, FreeHandleFn> =
                unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
            let exec_direct_w: Symbol<'_, ExecDirectWFn> =
                unsafe { library.get(b"SQLExecDirectW\0") }.expect("SQLExecDirectW");

            let mut stmt: SqlHandle = std::ptr::null_mut();
            // SAFETY: the connection is live and the buffers outlive the calls.
            unsafe {
                assert_eq!(alloc(SQL_HANDLE_STMT, handles.dbc, &mut stmt), SQL_SUCCESS);
                let mut sql =
                    wide("select name from customers where 1 = 0 and {fn UCASE('a')} = 'A'");
                assert_eq!(exec_direct_w(stmt, sql.as_mut_ptr(), -3), SQL_SUCCESS);
                assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
            }

            assert_eq!(
                reported_query(&report, "exec_direct ", 5).as_deref(),
                Some("select name from customers where 1 = 0 and UCASE('a') = 'A'")
            );
            free_pair(library, &handles);
        },
    );
}

/// The text retained across the data-at-execution split and sent on the final
/// `SQLParamData` is the normalized text.
#[test]
fn exec_direct_data_at_execution_retains_normalized_text() {
    let temp = tempfile::tempdir().expect("tempdir");
    let report = temp.path().join("report.log");
    let report_text = report.to_str().expect("report path").to_owned();

    with_mock_env(
        "",
        &[("MOCK_SIDECAR_REPORT", report_text.as_str())],
        |library| {
            let handles = alloc_pair(library);
            assert_eq!(sql_connect(library, handles.dbc, "", ""), SQL_SUCCESS);

            let alloc: Symbol<'_, AllocHandleFn> =
                unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
            let free: Symbol<'_, FreeHandleFn> =
                unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
            let bind_parameter: Symbol<'_, BindParameterFn> =
                unsafe { library.get(b"SQLBindParameter\0") }.expect("SQLBindParameter");
            let exec_direct: Symbol<'_, ExecDirectFn> =
                unsafe { library.get(b"SQLExecDirect\0") }.expect("SQLExecDirect");
            let param_data: Symbol<'_, ParamDataFn> =
                unsafe { library.get(b"SQLParamData\0") }.expect("SQLParamData");
            let put_data: Symbol<'_, PutDataFn> =
                unsafe { library.get(b"SQLPutData\0") }.expect("SQLPutData");

            let mut stmt: SqlHandle = std::ptr::null_mut();
            // SAFETY: the connection is live and the buffers outlive the calls.
            unsafe {
                assert_eq!(alloc(SQL_HANDLE_STMT, handles.dbc, &mut stmt), SQL_SUCCESS);

                let token = 7usize as *mut c_void;
                let mut indicator: isize = SQL_DATA_AT_EXEC;
                assert_eq!(
                    bind_parameter(
                        stmt,
                        1,
                        SQL_PARAM_INPUT,
                        SQL_C_CHAR,
                        SQL_VARCHAR,
                        10,
                        0,
                        token,
                        0,
                        &mut indicator,
                    ),
                    SQL_SUCCESS
                );

                // The data-at-execution split is host-local: no wire line before
                // the final SQLParamData.
                let mut sql = b"SELECT [name] FROM [customers] WHERE customer_id = ? AND {fn UCASE('a')} = 'A'\0".to_vec();
                assert_eq!(reported_lines(&report, "exec_direct "), 0);
                assert_eq!(exec_direct(stmt, sql.as_mut_ptr(), -3), SQL_NEED_DATA);
                assert_eq!(reported_lines(&report, "exec_direct "), 0);

                let mut reported: *mut c_void = std::ptr::null_mut();
                assert_eq!(param_data(stmt, &mut reported), SQL_NEED_DATA);
                assert_eq!(reported, token);

                let mut chunk = b"1".to_vec();
                assert_eq!(put_data(stmt, chunk.as_mut_ptr().cast(), 1), SQL_SUCCESS);

                assert_eq!(reported_lines(&report, "exec_direct "), 0);
                let mut reported: *mut c_void = std::ptr::null_mut();
                assert_eq!(param_data(stmt, &mut reported), SQL_SUCCESS);
                assert_eq!(reported_lines(&report, "exec_direct "), 1);

                assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
            }

            assert_eq!(
                reported_query(&report, "exec_direct ", 5).as_deref(),
                Some("SELECT [name] FROM [customers] WHERE customer_id = '1' AND UCASE('a') = 'A'")
            );
            free_pair(library, &handles);
        },
    );
}

/// `SQLPrepare` normalizes a date escape before the wire.
#[test]
fn prepare_normalizes_before_the_wire() {
    let temp = tempfile::tempdir().expect("tempdir");
    let report = temp.path().join("report.log");
    let report_text = report.to_str().expect("report path").to_owned();

    with_mock_env(
        "",
        &[("MOCK_SIDECAR_REPORT", report_text.as_str())],
        |library| {
            let handles = alloc_pair(library);
            assert_eq!(sql_connect(library, handles.dbc, "", ""), SQL_SUCCESS);

            let alloc: Symbol<'_, AllocHandleFn> =
                unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
            let free: Symbol<'_, FreeHandleFn> =
                unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
            let prepare: Symbol<'_, PrepareFn> =
                unsafe { library.get(b"SQLPrepare\0") }.expect("SQLPrepare");

            let mut stmt: SqlHandle = std::ptr::null_mut();
            // SAFETY: the connection is live and the buffers outlive the calls.
            unsafe {
                assert_eq!(alloc(SQL_HANDLE_STMT, handles.dbc, &mut stmt), SQL_SUCCESS);
                let mut sql = b"SELECT {d '2020-01-31'} FROM t\0".to_vec();
                assert_eq!(prepare(stmt, sql.as_mut_ptr(), -3), SQL_SUCCESS);
                assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
            }

            assert_eq!(
                reported_query(&report, "prepare ", 3).as_deref(),
                Some("SELECT DATE '2020-01-31' FROM t")
            );
            free_pair(library, &handles);
        },
    );
}

/// Normalization preserves `?` positions, so a prepared parametrized statement
/// reports the same `SQLNumParams` count.
#[test]
fn prepare_marker_count_unchanged_after_normalization() {
    let temp = tempfile::tempdir().expect("tempdir");
    let report = temp.path().join("report.log");
    let report_text = report.to_str().expect("report path").to_owned();

    with_mock_env(
        "",
        &[("MOCK_SIDECAR_REPORT", report_text.as_str())],
        |library| {
            let handles = alloc_pair(library);
            assert_eq!(sql_connect(library, handles.dbc, "", ""), SQL_SUCCESS);

            let alloc: Symbol<'_, AllocHandleFn> =
                unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
            let free: Symbol<'_, FreeHandleFn> =
                unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
            let prepare: Symbol<'_, PrepareFn> =
                unsafe { library.get(b"SQLPrepare\0") }.expect("SQLPrepare");
            let num_params: Symbol<'_, NumParamsFn> =
                unsafe { library.get(b"SQLNumParams\0") }.expect("SQLNumParams");

            let mut stmt: SqlHandle = std::ptr::null_mut();
            let mut count: i16 = -1;
            // SAFETY: the connection is live and the buffers outlive the calls.
            unsafe {
                assert_eq!(alloc(SQL_HANDLE_STMT, handles.dbc, &mut stmt), SQL_SUCCESS);
                let mut sql = b"UPDATE [t] SET [a] = {fn UCASE(?)} WHERE [b] = ?\0".to_vec();
                assert_eq!(prepare(stmt, sql.as_mut_ptr(), -3), SQL_SUCCESS);
                assert_eq!(num_params(stmt, &mut count), SQL_SUCCESS);
                assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
            }

            assert_eq!(count, 2);
            assert_eq!(
                reported_query(&report, "prepare ", 3).as_deref(),
                Some("UPDATE [t] SET [a] = UCASE(?) WHERE [b] = ?")
            );
            free_pair(library, &handles);
        },
    );
}

/// `SQLPrepareW` normalizes a `{fn CONVERT}` escape before the wire.
#[test]
fn prepare_w_normalizes_before_the_wire() {
    let temp = tempfile::tempdir().expect("tempdir");
    let report = temp.path().join("report.log");
    let report_text = report.to_str().expect("report path").to_owned();

    with_mock_env(
        "",
        &[("MOCK_SIDECAR_REPORT", report_text.as_str())],
        |library| {
            let handles = alloc_pair(library);
            assert_eq!(sql_connect(library, handles.dbc, "", ""), SQL_SUCCESS);

            let alloc: Symbol<'_, AllocHandleFn> =
                unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
            let free: Symbol<'_, FreeHandleFn> =
                unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
            let prepare_w: Symbol<'_, PrepareWFn> =
                unsafe { library.get(b"SQLPrepareW\0") }.expect("SQLPrepareW");

            let mut stmt: SqlHandle = std::ptr::null_mut();
            // SAFETY: the connection is live and the buffers outlive the calls.
            unsafe {
                assert_eq!(alloc(SQL_HANDLE_STMT, handles.dbc, &mut stmt), SQL_SUCCESS);
                let mut sql = wide("SELECT {fn CONVERT(c, SQL_INTEGER)} FROM t");
                assert_eq!(prepare_w(stmt, sql.as_mut_ptr(), -3), SQL_SUCCESS);
                assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
            }

            assert_eq!(
                reported_query(&report, "prepare ", 3).as_deref(),
                Some("SELECT CONVERT(c, SQL_INTEGER) FROM t")
            );
            free_pair(library, &handles);
        },
    );
}

/// Every formerly rejected T-SQL class passes through the six SQL-bearing
/// entrypoints: `SQLNativeSql`/`W` returns T-SQL unchanged and unwraps ODBC
/// escapes, and `SQLExecDirect`/`W` and `SQLPrepare`/`W` forward without
/// `HYC00` and post no rejection diagnostic (ADR 0017 §2, ADR 0043).
#[test]
fn recognized_t_sql_passes_through_the_dll() {
    let temp = tempfile::tempdir().expect("tempdir");
    let report = temp.path().join("report.log");
    let report_text = report.to_str().expect("report path").to_owned();

    with_mock_env(
        "",
        &[("MOCK_SIDECAR_REPORT", report_text.as_str())],
        |library| {
            let handles = alloc_pair(library);
            // SAFETY: the symbol has the ODBC ABI asserted above.
            let get_diag_rec: Symbol<'_, GetDiagRecFn> =
                unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
            assert_eq!(
                sql_connect(library, handles.dbc, "", ""),
                SQL_SUCCESS,
                "connect: {}",
                String::from_utf8_lossy(&diagnostic_message(
                    *get_diag_rec,
                    SQL_HANDLE_DBC,
                    handles.dbc
                ))
            );

            // SAFETY: symbols resolved with the signatures the driver exports.
            let alloc: Symbol<'_, AllocHandleFn> =
                unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
            let free: Symbol<'_, FreeHandleFn> =
                unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
            let free_stmt: Symbol<'_, FreeStmtFn> =
                unsafe { library.get(b"SQLFreeStmt\0") }.expect("SQLFreeStmt");
            let native_sql: Symbol<'_, NativeSqlFn> =
                unsafe { library.get(b"SQLNativeSql\0") }.expect("SQLNativeSql");
            let native_sql_w: Symbol<'_, NativeSqlWFn> =
                unsafe { library.get(b"SQLNativeSqlW\0") }.expect("SQLNativeSqlW");
            let exec_direct: Symbol<'_, ExecDirectFn> =
                unsafe { library.get(b"SQLExecDirect\0") }.expect("SQLExecDirect");
            let exec_direct_w: Symbol<'_, ExecDirectWFn> =
                unsafe { library.get(b"SQLExecDirectW\0") }.expect("SQLExecDirectW");
            let prepare: Symbol<'_, PrepareFn> =
                unsafe { library.get(b"SQLPrepare\0") }.expect("SQLPrepare");
            let prepare_w: Symbol<'_, PrepareWFn> =
                unsafe { library.get(b"SQLPrepareW\0") }.expect("SQLPrepareW");

            let mut stmt: SqlHandle = std::ptr::null_mut();
            // SAFETY: the output pointer is writable and the connection is live.
            assert_eq!(
                unsafe { alloc(SQL_HANDLE_STMT, handles.dbc, &mut stmt) },
                SQL_SUCCESS
            );

            // The ANSI form returns the input unchanged for every formerly
            // rejected class, except where a §3 mapping applies.
            for (input, expected) in [
                ("set nocount on", "set nocount on"),
                ("SELECT 1\nGO\nSELECT 2", "SELECT 1\nGO\nSELECT 2"),
                ("SELECT name FROM #temp", "SELECT name FROM #temp"),
                ("SELECT 0x0001ff", "SELECT 0x0001ff"),
                (
                    "SELECT CAST('6f9619ff-8b86-d011-b42d-00c04fc964ff' AS uniqueidentifier)",
                    "SELECT CAST('6f9619ff-8b86-d011-b42d-00c04fc964ff' AS uniqueidentifier)",
                ),
                (
                    "SELECT TOP (5) PERCENT a FROM t",
                    "SELECT TOP (5) PERCENT a FROM t",
                ),
                ("SELECT ISNULL(a, 0) FROM t", "SELECT ISNULL(a, 0) FROM t"),
                ("SELECT GETDATE()", "SELECT GETDATE()"),
                ("SELECT {fn GETDATE()}", "SELECT GETDATE()"),
                ("SELECT TOP 5 a FROM t", "SELECT TOP 5 a FROM t"),
            ] {
                let mut text = encode_ansi(input);
                let mut out = vec![0xAAu8; expected.len() + 1];
                let mut length: i32 = -1;
                // SAFETY: the connection is live and the buffers outlive the call.
                let return_code = unsafe {
                    native_sql(
                        handles.dbc,
                        text.as_mut_ptr(),
                        text.len() as i32,
                        out.as_mut_ptr(),
                        out.len() as i32,
                        &mut length,
                    )
                };
                assert_eq!(return_code, SQL_SUCCESS, "SQLNativeSql({input:?})");
                assert_eq!(length, expected.len() as i32, "SQLNativeSql({input:?})");
                assert_eq!(
                    decode_ansi(&out[..expected.len()]),
                    expected,
                    "SQLNativeSql({input:?})"
                );
            }

            // The wide form keeps the same text as code units.
            for (input, expected) in [
                (
                    "SELECT TOP (5) PERCENT a FROM t",
                    "SELECT TOP (5) PERCENT a FROM t",
                ),
                ("SELECT {fn GETDATE()}", "SELECT GETDATE()"),
            ] {
                let expected_units: Vec<u16> = expected.encode_utf16().collect();
                let mut text: Vec<u16> = input.encode_utf16().collect();
                let mut out = vec![0xAAAAu16; expected_units.len() + 1];
                let mut length: i32 = -1;
                // SAFETY: the connection is live and the buffers outlive the call.
                let return_code = unsafe {
                    native_sql_w(
                        handles.dbc,
                        text.as_mut_ptr(),
                        text.len() as i32,
                        out.as_mut_ptr(),
                        out.len() as i32,
                        &mut length,
                    )
                };
                assert_eq!(return_code, SQL_SUCCESS, "SQLNativeSqlW({input:?})");
                assert_eq!(length, expected_units.len() as i32);
                assert_eq!(&out[..expected_units.len()], expected_units.as_slice());
            }

            // ExecDirect forwards the text without a rejection diagnostic; the
            // restored binary and GUID catalog shapes reach the mock.
            for query in [
                "select cast(0x0001ff as varbinary(3)) as bin_value",
                "select cast('6f9619ff-8b86-d011-b42d-00c04fc964ff' as uniqueidentifier) as guid_value",
                "set nocount on",
            ] {
                let mut text = encode_ansi(query);
                // SAFETY: the statement is live and the text outlives the call.
                assert_eq!(
                    unsafe { exec_direct(stmt, text.as_mut_ptr(), text.len() as i32) },
                    SQL_SUCCESS,
                    "SQLExecDirect({query:?})"
                );
                assert_eq!(
                    diagnostic_return(*get_diag_rec, SQL_HANDLE_STMT, stmt),
                    SQL_NO_DATA,
                    "SQLExecDirect({query:?}) posted a diagnostic"
                );
                // SAFETY: the statement is live.
                assert_eq!(unsafe { free_stmt(stmt, SQL_CLOSE) }, SQL_SUCCESS);
            }

            // Wide exec and both prepare forms forward too.
            let mut wide_guid: Vec<u16> =
                "select cast('6f9619ff-8b86-d011-b42d-00c04fc964ff' as uniqueidentifier) as guid_value"
                    .encode_utf16()
                    .collect();
            // SAFETY: the statement is live and the text outlives the call.
            assert_eq!(
                unsafe { exec_direct_w(stmt, wide_guid.as_mut_ptr(), wide_guid.len() as i32) },
                SQL_SUCCESS
            );
            assert_eq!(
                diagnostic_return(*get_diag_rec, SQL_HANDLE_STMT, stmt),
                SQL_NO_DATA
            );
            // SAFETY: the statement is live.
            assert_eq!(unsafe { free_stmt(stmt, SQL_CLOSE) }, SQL_SUCCESS);

            let mut binary = encode_ansi("select cast(0x0001ff as varbinary(3)) as bin_value");
            // SAFETY: the statement is live and the text outlives the call.
            assert_eq!(
                unsafe { prepare(stmt, binary.as_mut_ptr(), binary.len() as i32) },
                SQL_SUCCESS
            );
            assert_eq!(
                diagnostic_return(*get_diag_rec, SQL_HANDLE_STMT, stmt),
                SQL_NO_DATA
            );

            let mut wide_binary: Vec<u16> = "select cast(0x0001ff as varbinary(3)) as bin_value"
                .encode_utf16()
                .collect();
            // SAFETY: the statement is live and the text outlives the call.
            assert_eq!(
                unsafe { prepare_w(stmt, wide_binary.as_mut_ptr(), wide_binary.len() as i32) },
                SQL_SUCCESS
            );
            assert_eq!(
                diagnostic_return(*get_diag_rec, SQL_HANDLE_STMT, stmt),
                SQL_NO_DATA
            );

            // SAFETY: the statement and the pair are live.
            assert_eq!(unsafe { free(SQL_HANDLE_STMT, stmt) }, SQL_SUCCESS);
            free_pair(library, &handles);
        },
    );
}

/// `SQLBindParameter` through the real DLL: a negative `DecimalDigits` is
/// `HY104` for the time and timestamp SQL types, including the ODBC 2.x
/// aliases `SQL_TIME`/`SQL_TIMESTAMP`, and is ignored for an unmapped type.
#[test]
fn bind_parameter_decimal_digits_through_the_dll() {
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
    let bind_parameter: Symbol<'_, BindParameterFn> =
        unsafe { library.get(b"SQLBindParameter\0") }.expect("SQLBindParameter");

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

        let mut value = b"10:30:00\0".to_vec();
        let mut indicator: isize = 8;
        for parameter_type in [SQL_TYPE_TIME, SQL_TYPE_TIMESTAMP, SQL_TIME, SQL_TIMESTAMP] {
            assert_eq!(
                bind_parameter(
                    stmt,
                    1,
                    SQL_PARAM_INPUT,
                    SQL_C_CHAR,
                    parameter_type,
                    8,
                    -1,
                    value.as_mut_ptr().cast(),
                    value.len() as isize,
                    &mut indicator,
                ),
                SQL_ERROR,
                "ParameterType {parameter_type} negative DecimalDigits"
            );
            assert_eq!(
                diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
                *b"HY104",
                "ParameterType {parameter_type} negative DecimalDigits"
            );
        }

        // SQL_INTEGER ignores DecimalDigits.
        assert_eq!(
            bind_parameter(
                stmt,
                1,
                SQL_PARAM_INPUT,
                SQL_C_CHAR,
                SQL_INTEGER,
                8,
                -1,
                value.as_mut_ptr().cast(),
                value.len() as isize,
                &mut indicator,
            ),
            SQL_SUCCESS
        );

        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}
