#![allow(non_snake_case)]
// ABI test binaries are test-only; clippy's test allowances do not cover
// helper functions outside `#[test]`, and the DLL calls are raw C ABI.
#![allow(clippy::expect_used, clippy::panic, clippy::undocumented_unsafe_blocks)]

mod common;

use common::*;
use flex_odbc::odbc::SQLULEN;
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

        // 9. A length above the host bound is HY090 without reading the buffer.
        let mut tiny = [b'a' as u16; 8];
        frames = exec_direct_frames();
        assert_eq!(exec_direct_w(stmt, tiny.as_mut_ptr(), 1_000_000), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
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
fn describe_col_through_the_dll() {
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
    let describe_col: Symbol<'_, DescribeColFn> =
        unsafe { library.get(b"SQLDescribeCol\0") }.expect("SQLDescribeCol");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut name = [0u8; 64];
    let mut name_length: i16 = 0;
    let mut data_type: i16 = 0;
    let mut column_size: usize = 0;
    let mut decimal_digits: i16 = 0;
    let mut nullable: i16 = -1;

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
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );

        // The second column of the two-column select describes its metadata.
        let mut text = b"select customer_id, name from customers order by customer_id\0".to_vec();
        assert_eq!(exec_direct(stmt, text.as_mut_ptr(), -3), SQL_SUCCESS);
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
        assert_eq!(&name[..5], b"name\0");
        assert_eq!(data_type, -9);
        assert_eq!(column_size, 64);
        assert_eq!(decimal_digits, 0);
        assert_eq!(nullable, 0);

        // A three-byte buffer truncates to "na" with 01004 and the full length.
        let mut small = [0u8; 3];
        assert_eq!(
            describe_col(
                stmt,
                2,
                small.as_mut_ptr(),
                small.len() as i16,
                &mut name_length,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(name_length, 4);
        assert_eq!(&small[..], b"na\0");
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
                -1,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(return_code, SQL_SUCCESS_WITH_INFO);

        // Bookmark 0 and a column past the end are invalid descriptor indexes.
        assert_eq!(
            describe_col(
                stmt,
                0,
                name.as_mut_ptr(),
                name.len() as i16,
                &mut name_length,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"07009"
        );
        assert_eq!(
            describe_col(
                stmt,
                3,
                name.as_mut_ptr(),
                name.len() as i16,
                &mut name_length,
                &mut data_type,
                &mut column_size,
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
fn describe_col_w_through_the_dll() {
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
    let close_cursor: Symbol<'_, CloseCursorFn> =
        unsafe { library.get(b"SQLCloseCursor\0") }.expect("SQLCloseCursor");
    let free_stmt: Symbol<'_, FreeStmtFn> =
        unsafe { library.get(b"SQLFreeStmt\0") }.expect("SQLFreeStmt");
    let describe_col_w: Symbol<'_, DescribeColWFn> =
        unsafe { library.get(b"SQLDescribeColW\0") }.expect("SQLDescribeColW");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let sentinel: i16 = -12345;
    let mut name = [0xABCDu16; 64];
    let mut name_length: i16 = sentinel;
    let mut data_type: i16 = sentinel;
    let mut column_size: usize = usize::MAX;
    let mut decimal_digits: i16 = sentinel;
    let mut nullable: i16 = sentinel;

    // SAFETY: the caller supplies the writable output pointers for each call.
    let describe = |statement: SqlHandle,
                    column_number: u16,
                    column_name: *mut u16,
                    buffer_length: i16,
                    name_length: *mut i16,
                    data_type: *mut i16,
                    column_size: *mut usize,
                    decimal_digits: *mut i16,
                    nullable: *mut i16| {
        // SAFETY: forwarded from the caller; the driver guards a null name and
        // each null output pointer.
        unsafe {
            describe_col_w(
                statement,
                column_number,
                column_name,
                buffer_length,
                name_length,
                data_type,
                column_size,
                decimal_digits,
                nullable,
            )
        }
    };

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

        // 1. Before any execution the call is a function-sequence error.
        assert_eq!(
            describe(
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
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );

        // 2. Column 1 of the two-column select: the length is 11 WCHAR units,
        // not 22 bytes.
        let mut select = b"select customer_id, name from customers order by customer_id\0".to_vec();
        assert_eq!(exec_direct(stmt, select.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            describe(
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
        assert_eq!(name_length, 11);
        assert_eq!(&name[..12], wide("customer_id").as_slice());
        assert_eq!(data_type, 4);
        assert_eq!(column_size, 10);
        assert_eq!(decimal_digits, 0);
        assert_eq!(nullable, 0);

        // 3. Column 2 is `SQL_WVARCHAR`; `ColumnSizePtr` stays a character
        // count.
        assert_eq!(
            describe(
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
        assert_eq!(&name[..5], wide("name").as_slice());
        assert_eq!(data_type, -9);
        assert_eq!(column_size, 64);
        assert_eq!(decimal_digits, 0);
        assert_eq!(nullable, 0);

        // 4. A prepared credit-limit select describes from the prepared IRD.
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        let mut prepared = b"select credit_limit from customers order by customer_id\0".to_vec();
        assert_eq!(prepare(stmt, prepared.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            describe(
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
        assert_eq!(name_length, 12);
        assert_eq!(&name[..13], wide("credit_limit").as_slice());
        assert_eq!(data_type, 3);
        assert_eq!(column_size, 10);
        assert_eq!(decimal_digits, 2);
        assert_eq!(nullable, 0);

        // 5. A three-unit buffer copies "na" + NUL and reports the full count.
        assert_eq!(exec_direct(stmt, select.as_mut_ptr(), -3), SQL_SUCCESS);
        name.fill(0xABCD);
        assert_eq!(
            describe(
                stmt,
                2,
                name.as_mut_ptr(),
                3,
                &mut name_length,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(name_length, 4);
        assert_eq!(&name[..3], wide("na").as_slice());
        assert_eq!(name[3], 0xABCD);
        assert_eq!(data_type, -9);
        assert_eq!(column_size, 64);
        assert_eq!(decimal_digits, 0);
        assert_eq!(nullable, 0);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"01004"
        );

        // 6. An eight-unit buffer copies seven WCHARs, so the copy is counted in
        // units, not bytes.
        assert_eq!(
            describe(
                stmt,
                1,
                name.as_mut_ptr(),
                8,
                &mut name_length,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(name_length, 11);
        assert_eq!(&name[..8], wide("custome").as_slice());
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"01004"
        );

        // 7. A one-unit buffer writes only the NUL and still warns.
        assert_eq!(
            describe(
                stmt,
                2,
                name.as_mut_ptr(),
                1,
                &mut name_length,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(name_length, 4);
        assert_eq!(name[0], 0);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"01004"
        );

        // 8. A zero length leaves the buffer untouched and succeeds.
        name.fill(0xABCD);
        data_type = sentinel;
        column_size = usize::MAX;
        decimal_digits = sentinel;
        nullable = sentinel;
        assert_eq!(
            describe(
                stmt,
                2,
                name.as_mut_ptr(),
                0,
                &mut name_length,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_SUCCESS
        );
        assert_eq!(name_length, 4);
        assert!(name.iter().all(|&unit| unit == 0xABCD));
        assert_eq!(data_type, -9);
        assert_eq!(column_size, 64);
        assert_eq!(decimal_digits, 0);
        assert_eq!(nullable, 0);

        // 9. The successful call cleared the prior truncation diagnostic.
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

        // 10. A negative length is HY090 before any output is written.
        name.fill(0xABCD);
        name_length = sentinel;
        data_type = sentinel;
        column_size = usize::MAX;
        decimal_digits = sentinel;
        nullable = sentinel;
        assert_eq!(
            describe(
                stmt,
                2,
                name.as_mut_ptr(),
                -1,
                &mut name_length,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );
        assert!(name.iter().all(|&unit| unit == 0xABCD));
        assert_eq!(name_length, sentinel);
        assert_eq!(data_type, sentinel);
        assert_eq!(column_size, usize::MAX);
        assert_eq!(decimal_digits, sentinel);
        assert_eq!(nullable, sentinel);

        // 11. The column index is checked before the buffer length.
        assert_eq!(
            describe(
                stmt,
                3,
                name.as_mut_ptr(),
                -1,
                &mut name_length,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"07009"
        );

        // 12. Bookmark 0 and a column past the end are invalid descriptor
        // indexes.
        assert_eq!(
            describe(
                stmt,
                0,
                name.as_mut_ptr(),
                name.len() as i16,
                &mut name_length,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"07009"
        );
        assert_eq!(
            describe(
                stmt,
                3,
                name.as_mut_ptr(),
                name.len() as i16,
                &mut name_length,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"07009"
        );

        // 13. A null name buffer writes no name but still reports the length.
        assert_eq!(
            describe(
                stmt,
                2,
                std::ptr::null_mut(),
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
        assert_eq!(data_type, -9);
        assert_eq!(column_size, 64);
        assert_eq!(decimal_digits, 0);
        assert_eq!(nullable, 0);

        // 14. A null name-length pointer and null metadata pointers are
        // independently tolerated.
        assert_eq!(
            describe(
                stmt,
                2,
                name.as_mut_ptr(),
                name.len() as i16,
                std::ptr::null_mut(),
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_SUCCESS
        );
        assert_eq!(&name[..5], wide("name").as_slice());
        assert_eq!(data_type, -9);
        assert_eq!(
            describe(
                stmt,
                2,
                name.as_mut_ptr(),
                name.len() as i16,
                &mut name_length,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(name_length, 4);
        assert_eq!(&name[..5], wide("name").as_slice());

        // 15. Closing the directly executed cursor discards the IRD.
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(
            describe(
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
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );
        assert_eq!(exec_direct(stmt, select.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(free_stmt(stmt, SQL_CLOSE), SQL_SUCCESS);
        assert_eq!(
            describe(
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
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );

        // 16. A successful non-query reports 07005 before the index check.
        let mut non_query =
            b"create table row_count_temp (id int not null, name varchar(20) null)\0".to_vec();
        assert_eq!(exec_direct(stmt, non_query.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            describe(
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
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"07005"
        );
        assert_eq!(
            describe(
                stmt,
                3,
                name.as_mut_ptr(),
                name.len() as i16,
                &mut name_length,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"07005"
        );

        // 17. Null, wrong-type, freed, and post-disconnect handles are invalid.
        assert_eq!(
            describe(
                std::ptr::null_mut(),
                1,
                name.as_mut_ptr(),
                name.len() as i16,
                &mut name_length,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            describe(
                dbc,
                1,
                name.as_mut_ptr(),
                name.len() as i16,
                &mut name_length,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_INVALID_HANDLE
        );
        let mut freed_stmt: SqlHandle = std::ptr::null_mut();
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut freed_stmt), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_STMT, freed_stmt), SQL_SUCCESS);
        assert_eq!(
            describe(
                freed_stmt,
                1,
                name.as_mut_ptr(),
                name.len() as i16,
                &mut name_length,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(
            describe(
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
            SQL_INVALID_HANDLE
        );

        // SQLDisconnect invalidated the live statement handles, so only the
        // connection and environment remain to free.
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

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
fn col_attribute_through_the_dll() {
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
    let col_attribute: Symbol<'_, ColAttributeFn> =
        unsafe { library.get(b"SQLColAttribute\0") }.expect("SQLColAttribute");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut value: isize = 0;
    let mut name = [0u8; 64];
    let mut string_length: i16 = 0;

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
        assert_eq!(
            col_attribute(
                stmt,
                1,
                SQL_DESC_CONCISE_TYPE,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                &mut value,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );

        let mut text = b"select customer_id, name from customers order by customer_id\0".to_vec();
        assert_eq!(exec_direct(stmt, text.as_mut_ptr(), -3), SQL_SUCCESS);

        // The numeric core of the INTEGER column and the count.
        assert_eq!(
            col_attribute(
                stmt,
                1,
                SQL_DESC_CONCISE_TYPE,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                &mut value,
            ),
            SQL_SUCCESS
        );
        assert_eq!(value, 4);
        // Numeric fields ignore the character arguments, so a negative buffer
        // length there succeeds.
        assert_eq!(
            col_attribute(
                stmt,
                1,
                SQL_DESC_CONCISE_TYPE,
                std::ptr::null_mut(),
                -1,
                std::ptr::null_mut(),
                &mut value,
            ),
            SQL_SUCCESS
        );
        assert_eq!(value, 4);
        assert_eq!(
            col_attribute(
                stmt,
                99,
                SQL_DESC_COUNT,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                &mut value,
            ),
            SQL_SUCCESS
        );
        assert_eq!(value, 2);

        // The character name and its untruncated ANSI length.
        assert_eq!(
            col_attribute(
                stmt,
                1,
                SQL_DESC_NAME,
                name.as_mut_ptr().cast(),
                name.len() as i16,
                &mut string_length,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(string_length, 11);
        assert_eq!(&name[..12], b"customer_id\0");

        // A four-byte buffer truncates to "cus" and reports 01004.
        let mut small = [0u8; 4];
        assert_eq!(
            col_attribute(
                stmt,
                1,
                SQL_DESC_NAME,
                small.as_mut_ptr().cast(),
                small.len() as i16,
                &mut string_length,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(string_length, 11);
        assert_eq!(&small, b"cus\0");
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
                -1,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(return_code, SQL_SUCCESS_WITH_INFO);

        // A null character buffer writes no text but still reports the length.
        assert_eq!(
            col_attribute(
                stmt,
                1,
                SQL_DESC_NAME,
                std::ptr::null_mut(),
                name.len() as i16,
                &mut string_length,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(string_length, 11);

        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

#[test]
fn col_attribute_w_through_the_dll() {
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
    let close_cursor: Symbol<'_, CloseCursorFn> =
        unsafe { library.get(b"SQLCloseCursor\0") }.expect("SQLCloseCursor");
    let free_stmt: Symbol<'_, FreeStmtFn> =
        unsafe { library.get(b"SQLFreeStmt\0") }.expect("SQLFreeStmt");
    let col_attribute: Symbol<'_, ColAttributeFn> =
        unsafe { library.get(b"SQLColAttribute\0") }.expect("SQLColAttribute");
    let col_attribute_w: Symbol<'_, ColAttributeFn> =
        unsafe { library.get(b"SQLColAttributeW\0") }.expect("SQLColAttributeW");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let sentinel: i16 = -12345;

    // Width-agnostic convenience wrappers around the wide entrypoint.
    let attribute = |statement: SqlHandle,
                     column: u16,
                     field: u16,
                     character: *mut u16,
                     buffer_length: i16,
                     string_length: *mut i16,
                     numeric: *mut isize| {
        // SAFETY: forwarded from the caller; the driver guards null pointers.
        unsafe {
            col_attribute_w(
                statement,
                column,
                field,
                character.cast(),
                buffer_length,
                string_length,
                numeric,
            )
        }
    };
    let numeric = |statement: SqlHandle, column: u16, field: u16| -> isize {
        let mut value: isize = isize::MIN;
        assert_eq!(
            attribute(
                statement,
                column,
                field,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                &mut value,
            ),
            SQL_SUCCESS
        );
        value
    };
    let character = |statement: SqlHandle,
                     column: u16,
                     field: u16,
                     buffer_length: i16|
     -> (i16, [u16; 64], i16) {
        let mut buffer = [0xABCDu16; 64];
        let mut length: i16 = sentinel;
        let return_code = attribute(
            statement,
            column,
            field,
            buffer.as_mut_ptr(),
            buffer_length,
            &mut length,
            std::ptr::null_mut(),
        );
        (return_code, buffer, length)
    };
    let no_diagnostic = |statement: SqlHandle| {
        let mut state = [0u8; 6];
        let mut native_error: i32 = 0;
        let mut message = [0u8; 64];
        let mut message_length: i16 = 0;
        // SAFETY: buffers are sized for the call.
        assert_eq!(
            unsafe {
                get_diag_rec(
                    SQL_HANDLE_STMT,
                    statement,
                    1,
                    state.as_mut_ptr(),
                    &mut native_error,
                    message.as_mut_ptr(),
                    message.len() as i16,
                    &mut message_length,
                )
            },
            SQL_NO_DATA
        );
    };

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

        // 1. Before any execution the call is a function-sequence error, even
        // for the count.
        assert_eq!(
            attribute(
                stmt,
                1,
                SQL_DESC_CONCISE_TYPE,
                std::ptr::null_mut(),
                64,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );
        assert_eq!(
            attribute(
                stmt,
                99,
                SQL_DESC_COUNT,
                std::ptr::null_mut(),
                -1,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );

        // 2. The INTEGER and WVARCHAR columns expose the captured numeric core
        // and informational fields.
        let mut select = b"select customer_id, name from customers order by customer_id\0".to_vec();
        assert_eq!(exec_direct(stmt, select.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(numeric(stmt, 1, SQL_DESC_CONCISE_TYPE), 4);
        assert_eq!(numeric(stmt, 1, SQL_DESC_TYPE), 4);
        assert_eq!(numeric(stmt, 1, SQL_DESC_NULLABLE), 0);
        assert_eq!(numeric(stmt, 1, SQL_DESC_PRECISION), 10);
        assert_eq!(numeric(stmt, 1, SQL_COLUMN_PRECISION), 10);
        assert_eq!(numeric(stmt, 1, SQL_DESC_SCALE), 0);
        assert_eq!(numeric(stmt, 1, SQL_COLUMN_SCALE), 0);
        assert_eq!(numeric(stmt, 1, SQL_DESC_LENGTH), 10);
        assert_eq!(numeric(stmt, 1, SQL_COLUMN_LENGTH), 4);
        assert_eq!(numeric(stmt, 1, SQL_DESC_OCTET_LENGTH), 4);
        assert_eq!(numeric(stmt, 1, SQL_DESC_DISPLAY_SIZE), 11);
        assert_eq!(numeric(stmt, 1, SQL_DESC_UNSIGNED), 0);
        assert_eq!(numeric(stmt, 1, SQL_DESC_UPDATABLE), 2);
        assert_eq!(numeric(stmt, 1, SQL_DESC_SEARCHABLE), 2);
        assert_eq!(numeric(stmt, 1, SQL_DESC_CASE_SENSITIVE), 0);
        assert_eq!(numeric(stmt, 1, SQL_DESC_AUTO_UNIQUE_VALUE), 0);
        assert_eq!(numeric(stmt, 1, SQL_DESC_NUM_PREC_RADIX), 10);
        assert_eq!(numeric(stmt, 1, SQL_DESC_FIXED_PREC_SCALE), 0);
        assert_eq!(numeric(stmt, 1, SQL_DESC_UNNAMED), 0);
        assert_eq!(numeric(stmt, 2, SQL_DESC_CONCISE_TYPE), -9);
        assert_eq!(numeric(stmt, 2, SQL_DESC_PRECISION), 64);
        assert_eq!(numeric(stmt, 2, SQL_DESC_LENGTH), 64);
        assert_eq!(numeric(stmt, 2, SQL_COLUMN_LENGTH), 128);
        assert_eq!(numeric(stmt, 2, SQL_DESC_OCTET_LENGTH), 128);
        assert_eq!(numeric(stmt, 2, SQL_DESC_DISPLAY_SIZE), 64);
        assert_eq!(numeric(stmt, 2, SQL_DESC_UNSIGNED), 1);
        assert_eq!(numeric(stmt, 2, SQL_DESC_SEARCHABLE), 3);
        assert_eq!(numeric(stmt, 2, SQL_DESC_NUM_PREC_RADIX), 0);

        // 3. COUNT ignores the column, the buffer length, and the character
        // pointer; a null numeric output is tolerated.
        let mut count: isize = 0;
        assert_eq!(
            attribute(
                stmt,
                99,
                SQL_DESC_COUNT,
                std::ptr::null_mut(),
                -1,
                std::ptr::null_mut(),
                &mut count,
            ),
            SQL_SUCCESS
        );
        assert_eq!(count, 2);
        assert_eq!(
            attribute(
                stmt,
                99,
                SQL_DESC_COUNT,
                std::ptr::null_mut(),
                -1,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );

        // 4. NAME reports bytes in the wide form and bytes in the ANSI form.
        let (code, buffer, length) = character(stmt, 1, SQL_DESC_NAME, 64);
        assert_eq!(code, SQL_SUCCESS);
        assert_eq!(length, 22);
        assert_eq!(&buffer[..12], wide("customer_id").as_slice());
        let mut ansi_name = [0u8; 64];
        let mut ansi_length: i16 = sentinel;
        assert_eq!(
            col_attribute(
                stmt,
                1,
                SQL_DESC_NAME,
                ansi_name.as_mut_ptr().cast(),
                ansi_name.len() as i16,
                &mut ansi_length,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(ansi_length, 11);
        assert_eq!(&ansi_name[..12], b"customer_id\0");

        // 5. Character fields report byte lengths; the source names are empty.
        let (code, buffer, length) = character(stmt, 1, SQL_DESC_TYPE_NAME, 64);
        assert_eq!(code, SQL_SUCCESS);
        assert_eq!(length, 6);
        assert_eq!(&buffer[..4], wide("int").as_slice());
        let (code, buffer, length) = character(stmt, 2, SQL_DESC_TYPE_NAME, 64);
        assert_eq!(code, SQL_SUCCESS);
        assert_eq!(length, 16);
        assert_eq!(&buffer[..9], wide("nvarchar").as_slice());
        let (code, buffer, length) = character(stmt, 2, SQL_DESC_LITERAL_PREFIX, 64);
        assert_eq!(code, SQL_SUCCESS);
        assert_eq!(length, 4);
        assert_eq!(&buffer[..3], wide("N'").as_slice());
        let (code, buffer, length) = character(stmt, 2, SQL_DESC_LITERAL_SUFFIX, 64);
        assert_eq!(code, SQL_SUCCESS);
        assert_eq!(length, 2);
        assert_eq!(&buffer[..2], wide("'").as_slice());
        let (code, buffer, length) = character(stmt, 1, SQL_DESC_LABEL, 64);
        assert_eq!(code, SQL_SUCCESS);
        assert_eq!(length, 22);
        assert_eq!(&buffer[..12], wide("customer_id").as_slice());
        for field in [
            SQL_DESC_TABLE_NAME,
            SQL_DESC_BASE_COLUMN_NAME,
            SQL_DESC_BASE_TABLE_NAME,
            SQL_DESC_SCHEMA_NAME,
            SQL_DESC_CATALOG_NAME,
        ] {
            let (code, buffer, length) = character(stmt, 1, field, 64);
            assert_eq!(code, SQL_SUCCESS, "field {field}");
            assert_eq!(length, 0, "field {field}");
            assert_eq!(buffer[0], 0, "field {field}");
        }

        // 6. A prepared DECIMAL IRD reports its numeric fields and count 1.
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        let mut prepared = b"select credit_limit from customers order by customer_id\0".to_vec();
        assert_eq!(prepare(stmt, prepared.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(numeric(stmt, 1, SQL_DESC_CONCISE_TYPE), 3);
        assert_eq!(numeric(stmt, 1, SQL_DESC_TYPE), 3);
        assert_eq!(numeric(stmt, 1, SQL_DESC_PRECISION), 10);
        assert_eq!(numeric(stmt, 1, SQL_DESC_SCALE), 2);
        assert_eq!(numeric(stmt, 1, SQL_DESC_LENGTH), 10);
        assert_eq!(numeric(stmt, 1, SQL_DESC_OCTET_LENGTH), 12);
        assert_eq!(
            attribute(
                stmt,
                99,
                SQL_DESC_COUNT,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                &mut count,
            ),
            SQL_SUCCESS
        );
        assert_eq!(count, 1);
        let (code, buffer, length) = character(stmt, 1, SQL_DESC_NAME, 64);
        assert_eq!(code, SQL_SUCCESS);
        assert_eq!(length, 24);
        assert_eq!(&buffer[..13], wide("credit_limit").as_slice());

        // 7. Six bytes keeps `cu` + NUL and warns with the full byte count.
        assert_eq!(exec_direct(stmt, select.as_mut_ptr(), -3), SQL_SUCCESS);
        let (code, buffer, length) = character(stmt, 1, SQL_DESC_NAME, 6);
        assert_eq!(code, SQL_SUCCESS_WITH_INFO);
        assert_eq!(length, 22);
        assert_eq!(&buffer[..3], &[b'c' as u16, b'u' as u16, 0]);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"01004"
        );

        // 8. Twenty-two bytes truncates to ten units; 24 fits and clears the
        // prior warning.
        let (code, buffer, length) = character(stmt, 1, SQL_DESC_NAME, 22);
        assert_eq!(code, SQL_SUCCESS_WITH_INFO);
        assert_eq!(length, 22);
        assert_eq!(&buffer[..11], wide("customer_i").as_slice());
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"01004"
        );
        let (code, buffer, length) = character(stmt, 1, SQL_DESC_NAME, 24);
        assert_eq!(code, SQL_SUCCESS);
        assert_eq!(length, 22);
        assert_eq!(&buffer[..12], wide("customer_id").as_slice());
        no_diagnostic(stmt);

        // 9. A zero length leaves the buffer untouched and succeeds.
        let (code, buffer, length) = character(stmt, 1, SQL_DESC_NAME, 0);
        assert_eq!(code, SQL_SUCCESS);
        assert_eq!(length, 22);
        assert!(buffer.iter().all(|&unit| unit == 0xABCD));
        no_diagnostic(stmt);

        // 10. A negative character buffer length is HY090 with nothing written.
        let (code, buffer, length) = character(stmt, 1, SQL_DESC_NAME, -2);
        assert_eq!(code, SQL_ERROR);
        assert_eq!(length, sentinel);
        assert!(buffer.iter().all(|&unit| unit == 0xABCD));
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );

        // 11. An odd byte length is HY090 with nothing written.
        let (code, buffer, length) = character(stmt, 1, SQL_DESC_NAME, 7);
        assert_eq!(code, SQL_ERROR);
        assert_eq!(length, sentinel);
        assert!(buffer.iter().all(|&unit| unit == 0xABCD));
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );

        // 12. A numeric field ignores the character arguments entirely.
        let mut value: isize = 0;
        assert_eq!(
            attribute(
                stmt,
                1,
                SQL_DESC_CONCISE_TYPE,
                std::ptr::null_mut(),
                -2,
                std::ptr::null_mut(),
                &mut value,
            ),
            SQL_SUCCESS
        );
        assert_eq!(value, 4);

        // 13. The field check precedes the buffer length.
        assert_eq!(
            attribute(
                stmt,
                1,
                9999,
                std::ptr::null_mut(),
                -2,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY091"
        );

        // 14. The column index precedes both the field and the buffer length.
        assert_eq!(
            attribute(
                stmt,
                3,
                9999,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"07009"
        );
        assert_eq!(
            attribute(
                stmt,
                3,
                SQL_DESC_NAME,
                std::ptr::null_mut(),
                -2,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"07009"
        );
        assert_eq!(
            attribute(
                stmt,
                0,
                SQL_DESC_NAME,
                std::ptr::null_mut(),
                64,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"07009"
        );

        // 15. A non-query reports count 0 and 07005 before the index check.
        let mut non_query =
            b"create table row_count_temp (id int not null, name varchar(20) null)\0".to_vec();
        assert_eq!(exec_direct(stmt, non_query.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            attribute(
                stmt,
                99,
                SQL_DESC_COUNT,
                std::ptr::null_mut(),
                -1,
                std::ptr::null_mut(),
                &mut count,
            ),
            SQL_SUCCESS
        );
        assert_eq!(count, 0);
        for column in [1, 3] {
            assert_eq!(
                attribute(
                    stmt,
                    column,
                    SQL_DESC_CONCISE_TYPE,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                ),
                SQL_ERROR
            );
            assert_eq!(
                diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
                *b"07005"
            );
        }

        // 16. Null output pointers are independently tolerated.
        assert_eq!(exec_direct(stmt, select.as_mut_ptr(), -3), SQL_SUCCESS);
        let mut text = [0xABCDu16; 64];
        assert_eq!(
            attribute(
                stmt,
                1,
                SQL_DESC_NAME,
                text.as_mut_ptr(),
                64,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(&text[..12], wide("customer_id").as_slice());
        let mut length: i16 = sentinel;
        assert_eq!(
            attribute(
                stmt,
                1,
                SQL_DESC_NAME,
                std::ptr::null_mut(),
                64,
                &mut length,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(length, 22);
        assert_eq!(
            attribute(
                stmt,
                1,
                SQL_DESC_CONCISE_TYPE,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );

        // 17. A closed cursor discards the IRD for both close paths.
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(
            attribute(
                stmt,
                1,
                SQL_DESC_CONCISE_TYPE,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );
        assert_eq!(exec_direct(stmt, select.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(free_stmt(stmt, SQL_CLOSE), SQL_SUCCESS);
        assert_eq!(
            attribute(
                stmt,
                1,
                SQL_DESC_CONCISE_TYPE,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );

        // 18. Null, wrong-type, freed, and post-disconnect handles are invalid.
        assert_eq!(
            attribute(
                std::ptr::null_mut(),
                1,
                SQL_DESC_CONCISE_TYPE,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            attribute(
                dbc,
                1,
                SQL_DESC_CONCISE_TYPE,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_INVALID_HANDLE
        );
        let mut freed_stmt: SqlHandle = std::ptr::null_mut();
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut freed_stmt), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_STMT, freed_stmt), SQL_SUCCESS);
        assert_eq!(
            attribute(
                freed_stmt,
                1,
                SQL_DESC_CONCISE_TYPE,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(
            attribute(
                stmt,
                1,
                SQL_DESC_CONCISE_TYPE,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_INVALID_HANDLE
        );

        // SQLDisconnect invalidated the live statement handles, so only the
        // connection and environment remain to free.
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

        // SQLDisconnect invalidates the connection's live statements (D1).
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

        // A null target unbinds; the next fetch succeeds without writing.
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
        assert_eq!(indicator, 77);
        assert_eq!(data, [0xAAu8; 64]);

        // SQLFreeStmt(SQL_UNBIND) succeeds with nothing bound.
        assert_eq!(free_stmt(stmt, SQL_UNBIND), SQL_SUCCESS);

        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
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

        // 10. A length above the host bound is HY090 without reading the buffer.
        let mut tiny = [b'a' as u16; 8];
        frames = prepare_frames();
        assert_eq!(prepare_w(stmt, tiny.as_mut_ptr(), 1_000_000), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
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
    let set_stmt_attr: Symbol<'_, SetAttrFn> =
        unsafe { library.get(b"SQLSetStmtAttr\0") }.expect("SQLSetStmtAttr");
    let get_stmt_attr: Symbol<'_, GetAttrFn> =
        unsafe { library.get(b"SQLGetStmtAttr\0") }.expect("SQLGetStmtAttr");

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
        // An unimplemented forwarded attribute is HYC00 on get too.
        assert_eq!(
            get_stmt_attr(
                stmt,
                SQL_ATTR_METADATA_ID,
                std::ptr::addr_of_mut!(noscan).cast(),
                4,
                &mut length,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HYC00"
        );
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
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"HYC00"
        );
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
        assert_eq!(
            get_stmt_attr_w(
                stmt,
                SQL_ATTR_METADATA_ID,
                std::ptr::addr_of_mut!(noscan).cast(),
                4,
                &mut length,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HYC00"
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

            // SQL_GETDATA_EXTENSIONS stays ANY_COLUMN | ANY_ORDER.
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
            assert_eq!(mask, 3);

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
                0x04, 0x00, 0x01, 0x88, 0x13, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0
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

/// `SQLExecDirect` normalizes `TOP` to ANSI before the wire.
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
                let mut sql = b"SELECT TOP 3 a FROM t\0".to_vec();
                assert_eq!(exec_direct(stmt, sql.as_mut_ptr(), -3), SQL_SUCCESS);
                assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
            }

            assert_eq!(
                reported_query(&report, "exec_direct ", 5).as_deref(),
                Some("SELECT a FROM t FETCH FIRST 3 ROWS ONLY")
            );
            free_pair(library, &handles);
        },
    );
}

/// `SQLExecDirectW` normalizes bracketed identifiers before the wire.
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
                let mut sql = wide("SELECT [col] FROM [t]");
                assert_eq!(exec_direct_w(stmt, sql.as_mut_ptr(), -3), SQL_SUCCESS);
                assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
            }

            assert_eq!(
                reported_query(&report, "exec_direct ", 5).as_deref(),
                Some("SELECT \"col\" FROM \"t\"")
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
                let mut sql = b"SELECT [name] FROM [customers] WHERE customer_id = ?\0".to_vec();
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
                Some("SELECT \"name\" FROM \"customers\" WHERE customer_id = '1'")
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
                let mut sql = b"UPDATE [t] SET [a] = ? WHERE [b] = ?\0".to_vec();
                assert_eq!(prepare(stmt, sql.as_mut_ptr(), -3), SQL_SUCCESS);
                assert_eq!(num_params(stmt, &mut count), SQL_SUCCESS);
                assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
            }

            assert_eq!(count, 2);
            assert_eq!(
                reported_query(&report, "prepare ", 3).as_deref(),
                Some("UPDATE \"t\" SET \"a\" = ? WHERE \"b\" = ?")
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
                Some("SELECT CAST(c AS INTEGER) FROM t")
            );
            free_pair(library, &handles);
        },
    );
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

/// Every formerly rejected T-SQL class passes through the six SQL-bearing
/// entrypoints: `SQLNativeSql`/`W` returns the input unchanged (or the mapped
/// form for an unwrapped escape and a plain `TOP`), and `SQLExecDirect`/`W`
/// and `SQLPrepare`/`W` forward without `HYC00` and post no rejection
/// diagnostic (ADR 0017 §2).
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
                (
                    "SELECT TOP 5 a FROM t",
                    "SELECT a FROM t FETCH FIRST 5 ROWS ONLY",
                ),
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
