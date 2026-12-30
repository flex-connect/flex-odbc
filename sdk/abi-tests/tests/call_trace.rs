//! ABI: the driver-owned ODBC call trace log (ADR 0030).
//!
//! These tests load the real DLL, configure the driver key through
//! `DriverConfigFixture`, and prove the C ABI and the end-to-end trace file.
//! They never print raw connection strings, DSNs, or secrets in failure
//! messages.
//!
//! Build the driver with `--features test-trust-roots` and the mock first:
//! `cargo build -p flex-odbc --features test-trust-roots --target-dir target\test-dll`
//! and `cargo build -p flex-odbc-test-harness`, then set `FLEX_ODBC_DLL`.

#![allow(non_snake_case)]
#![allow(clippy::expect_used, clippy::panic, clippy::undocumented_unsafe_blocks)]
#![allow(clippy::too_many_arguments, clippy::too_many_lines)]

mod common;

use common::*;

type AllocEnvFn = unsafe extern "system" fn(*mut SqlHandle) -> SqlReturn;
type FreeEnvFn = unsafe extern "system" fn(SqlHandle) -> SqlReturn;
type AllocConnectFn = unsafe extern "system" fn(SqlHandle, *mut SqlHandle) -> SqlReturn;
type FreeConnectFn = unsafe extern "system" fn(SqlHandle) -> SqlReturn;
type BulkOperationsFn = unsafe extern "system" fn(SqlHandle, u16) -> SqlReturn;

const SQL_DRIVER_NAME: u16 = 6;
const SQL_OV_ODBC3: usize = 3;
const SQL_POSITION: u16 = 0;
const SQL_ADD: u16 = 4;

fn mock() -> PathBuf {
    let path = mock_sidecar_path();
    assert!(
        path.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        path.display()
    );
    path
}

fn ansi(text: &str) -> Vec<u8> {
    let mut bytes = text.as_bytes().to_vec();
    bytes.push(0);
    bytes
}

fn flush_trace() {
    static DLL_PATH: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    let path = DLL_PATH.get_or_init(dll_path);
    let Ok(library) = (unsafe { Library::new(path) }) else {
        return;
    };
    let Ok(flush) =
        (unsafe { library.get::<unsafe extern "system" fn()>(b"FlexOdbcTestFlushTrace\0") })
    else {
        return;
    };
    // SAFETY: the test-trust-roots seam takes no arguments and only drains the
    // trace writer queue.
    unsafe { flush() };
}

fn read_trace(path: &Path) -> String {
    flush_trace();
    std::fs::read_to_string(path).unwrap_or_default()
}

fn trace_lines(path: &Path) -> Vec<String> {
    read_trace(path).lines().map(str::to_owned).collect()
}

fn assert_contains(haystack: &str, needle: &str) {
    assert!(
        haystack.contains(needle),
        "expected substring missing from trace line"
    );
}

fn assert_not_contains(haystack: &str, needle: &str) {
    assert!(
        !haystack.contains(needle),
        "unexpected substring present in trace line"
    );
}

fn assert_line_format(line: &str) {
    // <UTC timestamp> tid=<thread id> <FunctionName> handle=<kind>:<token> args=[<args>] rc=<return code> sqlstate=<SQLSTATE or ->
    let (timestamp, rest) = line.split_once(' ').expect("timestamp and rest");
    assert_eq!(timestamp.len(), 24, "timestamp length");
    let bytes = timestamp.as_bytes();
    assert_eq!(bytes[4], b'-', "timestamp separator");
    assert_eq!(bytes[7], b'-', "timestamp separator");
    assert_eq!(bytes[10], b'T', "timestamp separator");
    assert_eq!(bytes[13], b':', "timestamp separator");
    assert_eq!(bytes[16], b':', "timestamp separator");
    assert_eq!(bytes[19], b'.', "timestamp separator");
    assert_eq!(bytes[23], b'Z', "timestamp suffix");
    for &index in &[0, 1, 2, 3, 5, 6, 8, 9, 11, 12, 14, 15, 17, 18, 20, 21, 22] {
        assert!(bytes[index].is_ascii_digit(), "timestamp digit at {index}");
    }
    let (tid_part, rest) = rest.split_once(' ').expect("tid and function");
    let tid = tid_part.strip_prefix("tid=").expect("tid=");
    assert!(
        !tid.is_empty() && tid.bytes().all(|b| b.is_ascii_digit()),
        "tid is decimal"
    );
    let (function, rest) = rest.split_once(' ').expect("function and handle");
    assert!(!function.is_empty(), "function name is present");
    let (handle_part, rest) = rest.split_once(' ').expect("handle and args");
    let handle = handle_part.strip_prefix("handle=").expect("handle=");
    let (kind, token) = handle.split_once(':').expect("kind:token");
    assert!(
        matches!(kind, "env" | "dbc" | "stmt" | "desc" | "none"),
        "handle kind is known"
    );
    assert!(
        token == "null" || (!token.is_empty() && token.bytes().all(|b| b.is_ascii_digit())),
        "handle token is decimal or null"
    );
    let (args_part, rest) = rest.rsplit_once(" rc=").expect("args and rc");
    assert!(args_part.starts_with("args=["), "args open bracket");
    assert!(args_part.ends_with(']'), "args close bracket");
    let (rc, sqlstate) = rest.split_once(" sqlstate=").expect("rc and sqlstate");
    assert!(!rc.is_empty(), "return code is present");
    assert!(sqlstate == "-" || sqlstate.len() == 5, "sqlstate shape");
}

fn assert_complete_lines(path: &Path) {
    let text = read_trace(path);
    if !text.is_empty() {
        assert!(text.ends_with('\n'), "trace file ends with a complete line");
    }
    for line in text.lines() {
        assert_line_format(line);
    }
}

fn state_or_dash(library: &Library, handle_type: i16, handle: SqlHandle) -> String {
    let mut state = [0u8; 6];
    let mut native: i32 = 0;
    let mut message = [0u8; 64];
    let mut text_len: i16 = 0;
    let rc = get_diag_rec(
        library,
        handle_type,
        handle,
        1,
        state.as_mut_ptr(),
        &mut native,
        message.as_mut_ptr(),
        message.len() as i16,
        &mut text_len,
    );
    if rc == SQL_SUCCESS || rc == SQL_SUCCESS_WITH_INFO {
        String::from_utf8_lossy(&state[..5]).into_owned()
    } else {
        "-".to_owned()
    }
}

fn alloc_env(library: &Library) -> SqlHandle {
    let mut env: SqlHandle = std::ptr::null_mut();
    assert_eq!(
        alloc_handle(library, SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
        SQL_SUCCESS
    );
    env
}

fn alloc_dbc(library: &Library, env: SqlHandle) -> SqlHandle {
    let mut dbc: SqlHandle = std::ptr::null_mut();
    assert_eq!(
        alloc_handle(library, SQL_HANDLE_DBC, env, &mut dbc),
        SQL_SUCCESS
    );
    dbc
}

fn alloc_stmt(library: &Library, dbc: SqlHandle) -> SqlHandle {
    let mut stmt: SqlHandle = std::ptr::null_mut();
    assert_eq!(
        alloc_handle(library, SQL_HANDLE_STMT, dbc, &mut stmt),
        SQL_SUCCESS
    );
    stmt
}

fn alloc_desc(library: &Library, dbc: SqlHandle) -> SqlHandle {
    let mut desc: SqlHandle = std::ptr::null_mut();
    assert_eq!(
        alloc_handle(library, SQL_HANDLE_DESC, dbc, &mut desc),
        SQL_SUCCESS
    );
    desc
}

fn free_handle(library: &Library, handle_type: i16, handle: SqlHandle) -> SqlReturn {
    free_handle_fn(library, handle_type, handle)
}

fn connect_mock(library: &Library, dbc: SqlHandle) -> SqlReturn {
    let mut server = ansi("mock");
    let mut user = ansi("u");
    let mut password = ansi("p");
    connect(
        library,
        dbc,
        server.as_mut_ptr(),
        SQL_NTS_LEN,
        user.as_mut_ptr(),
        SQL_NTS_LEN,
        password.as_mut_ptr(),
        SQL_NTS_LEN,
    )
}

fn disconnect(library: &Library, dbc: SqlHandle) -> SqlReturn {
    disconnect_fn(library, dbc)
}

fn exec_direct(library: &Library, stmt: SqlHandle, sql: &str) -> SqlReturn {
    let mut text = ansi(sql);
    exec_direct_fn(library, stmt, text.as_mut_ptr(), SQL_NTS_LEN as i32)
}

fn fetch(library: &Library, stmt: SqlHandle) -> SqlReturn {
    fetch_fn(library, stmt)
}

fn set_env_attr(
    library: &Library,
    env: SqlHandle,
    attribute: i32,
    value: *mut c_void,
    string_length: i32,
) -> SqlReturn {
    let set: Symbol<SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    unsafe { set(env, attribute, value, string_length) }
}

fn alloc_handle(
    library: &Library,
    handle_type: i16,
    input: SqlHandle,
    output: *mut SqlHandle,
) -> SqlReturn {
    let alloc: Symbol<AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    unsafe { alloc(handle_type, input, output) }
}

fn free_handle_fn(library: &Library, handle_type: i16, handle: SqlHandle) -> SqlReturn {
    let free: Symbol<FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    unsafe { free(handle_type, handle) }
}

fn connect(
    library: &Library,
    dbc: SqlHandle,
    server: *mut u8,
    server_len: i16,
    user: *mut u8,
    user_len: i16,
    password: *mut u8,
    password_len: i16,
) -> SqlReturn {
    let connect: Symbol<ConnectFn> = unsafe { library.get(b"SQLConnect\0") }.expect("SQLConnect");
    unsafe {
        connect(
            dbc,
            server,
            server_len,
            user,
            user_len,
            password,
            password_len,
        )
    }
}

fn disconnect_fn(library: &Library, dbc: SqlHandle) -> SqlReturn {
    let disconnect: Symbol<DisconnectFn> =
        unsafe { library.get(b"SQLDisconnect\0") }.expect("SQLDisconnect");
    unsafe { disconnect(dbc) }
}

fn exec_direct_fn(library: &Library, stmt: SqlHandle, text: *mut u8, text_len: i32) -> SqlReturn {
    let exec: Symbol<ExecDirectFn> =
        unsafe { library.get(b"SQLExecDirect\0") }.expect("SQLExecDirect");
    unsafe { exec(stmt, text, text_len) }
}

fn fetch_fn(library: &Library, stmt: SqlHandle) -> SqlReturn {
    let fetch: Symbol<FetchFn> = unsafe { library.get(b"SQLFetch\0") }.expect("SQLFetch");
    unsafe { fetch(stmt) }
}

fn copy_cmd() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().expect("temp dir");
    let source = PathBuf::from(std::env::var_os("SystemRoot").expect("SystemRoot"))
        .join("System32")
        .join("cmd.exe");
    let target = long_temp_path(dir.path()).join("cmd.exe");
    std::fs::copy(&source, &target).expect("copy cmd.exe");
    (dir, target)
}

struct CwdGuard {
    previous: PathBuf,
}

impl CwdGuard {
    fn enter(path: &Path) -> Self {
        let previous = std::env::current_dir().expect("current dir");
        std::env::set_current_dir(path).expect("set current dir");
        Self { previous }
    }
}

impl Drop for CwdGuard {
    fn drop(&mut self) {
        drop(std::env::set_current_dir(&self.previous));
    }
}

fn dir_entries(path: &Path) -> Vec<String> {
    let mut entries: Vec<String> = std::fs::read_dir(path)
        .map(|read| {
            read.filter_map(Result::ok)
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    entries.sort();
    entries
}

fn handle_token(line: &str, kind: &str) -> String {
    let marker = format!("handle={kind}:");
    let start = line.find(&marker).expect("handle marker") + marker.len();
    let rest = &line[start..];
    let end = rest.find(' ').expect("handle token end");
    rest[..end].to_owned()
}

fn get_env_attr(
    library: &Library,
    env: SqlHandle,
    attribute: i32,
    value: *mut c_void,
    buffer_length: i32,
    string_length: *mut i32,
) -> SqlReturn {
    let get: Symbol<GetAttrFn> = unsafe { library.get(b"SQLGetEnvAttr\0") }.expect("SQLGetEnvAttr");
    unsafe { get(env, attribute, value, buffer_length, string_length) }
}

fn get_connect_attr(
    library: &Library,
    dbc: SqlHandle,
    attribute: i32,
    value: *mut c_void,
    buffer_length: i32,
    string_length: *mut i32,
) -> SqlReturn {
    let get: Symbol<GetAttrFn> =
        unsafe { library.get(b"SQLGetConnectAttr\0") }.expect("SQLGetConnectAttr");
    unsafe { get(dbc, attribute, value, buffer_length, string_length) }
}

fn get_stmt_attr(
    library: &Library,
    stmt: SqlHandle,
    attribute: i32,
    value: *mut c_void,
    buffer_length: i32,
    string_length: *mut i32,
) -> SqlReturn {
    let get: Symbol<GetAttrFn> =
        unsafe { library.get(b"SQLGetStmtAttr\0") }.expect("SQLGetStmtAttr");
    unsafe { get(stmt, attribute, value, buffer_length, string_length) }
}

fn set_connect_attr(
    library: &Library,
    dbc: SqlHandle,
    attribute: i32,
    value: *mut c_void,
    string_length: i32,
) -> SqlReturn {
    let set: Symbol<SetAttrFn> =
        unsafe { library.get(b"SQLSetConnectAttr\0") }.expect("SQLSetConnectAttr");
    unsafe { set(dbc, attribute, value, string_length) }
}

fn set_stmt_attr(
    library: &Library,
    stmt: SqlHandle,
    attribute: i32,
    value: *mut c_void,
    string_length: i32,
) -> SqlReturn {
    let set: Symbol<SetAttrFn> =
        unsafe { library.get(b"SQLSetStmtAttr\0") }.expect("SQLSetStmtAttr");
    unsafe { set(stmt, attribute, value, string_length) }
}

fn get_info(
    library: &Library,
    dbc: SqlHandle,
    info_type: u16,
    value: *mut c_void,
    buffer_length: i16,
    string_length: *mut i16,
) -> SqlReturn {
    let get: Symbol<GetInfoFn> = unsafe { library.get(b"SQLGetInfo\0") }.expect("SQLGetInfo");
    unsafe { get(dbc, info_type, value, buffer_length, string_length) }
}

fn get_functions(
    library: &Library,
    dbc: SqlHandle,
    function_id: u16,
    supported: *mut u16,
) -> SqlReturn {
    let get: Symbol<GetFunctionsFn> =
        unsafe { library.get(b"SQLGetFunctions\0") }.expect("SQLGetFunctions");
    unsafe { get(dbc, function_id, supported) }
}

fn native_sql(
    library: &Library,
    dbc: SqlHandle,
    input: &str,
    output: &mut [u8],
    output_length: &mut i32,
) -> SqlReturn {
    let native: Symbol<NativeSqlFn> =
        unsafe { library.get(b"SQLNativeSql\0") }.expect("SQLNativeSql");
    let mut input = ansi(input);
    unsafe {
        native(
            dbc,
            input.as_mut_ptr(),
            SQL_NTS_LEN as i32,
            output.as_mut_ptr(),
            output.len() as i32,
            output_length,
        )
    }
}

fn end_tran(library: &Library, handle_type: i16, handle: SqlHandle, completion: i16) -> SqlReturn {
    let end: Symbol<EndTranFn> = unsafe { library.get(b"SQLEndTran\0") }.expect("SQLEndTran");
    unsafe { end(handle_type, handle, completion) }
}

fn cancel(library: &Library, stmt: SqlHandle) -> SqlReturn {
    let cancel: Symbol<CancelFn> = unsafe { library.get(b"SQLCancel\0") }.expect("SQLCancel");
    unsafe { cancel(stmt) }
}

fn cancel_handle(library: &Library, handle_type: i16, handle: SqlHandle) -> SqlReturn {
    let cancel: Symbol<CancelHandleFn> =
        unsafe { library.get(b"SQLCancelHandle\0") }.expect("SQLCancelHandle");
    unsafe { cancel(handle_type, handle) }
}

fn get_diag_rec(
    library: &Library,
    handle_type: i16,
    handle: SqlHandle,
    rec_number: i16,
    state: *mut u8,
    native: *mut i32,
    message: *mut u8,
    buffer_length: i16,
    text_length: *mut i16,
) -> SqlReturn {
    let get: Symbol<GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    unsafe {
        get(
            handle_type,
            handle,
            rec_number,
            state,
            native,
            message,
            buffer_length,
            text_length,
        )
    }
}

fn get_diag_field(
    library: &Library,
    handle_type: i16,
    handle: SqlHandle,
    rec_number: i16,
    identifier: i16,
    info: *mut c_void,
    buffer_length: i16,
    string_length: *mut i16,
) -> SqlReturn {
    let get: Symbol<GetDiagFieldFn> =
        unsafe { library.get(b"SQLGetDiagField\0") }.expect("SQLGetDiagField");
    unsafe {
        get(
            handle_type,
            handle,
            rec_number,
            identifier,
            info,
            buffer_length,
            string_length,
        )
    }
}

fn prepare(library: &Library, stmt: SqlHandle, sql: &str) -> SqlReturn {
    let prepare: Symbol<PrepareFn> = unsafe { library.get(b"SQLPrepare\0") }.expect("SQLPrepare");
    let mut text = ansi(sql);
    unsafe { prepare(stmt, text.as_mut_ptr(), SQL_NTS_LEN as i32) }
}

fn execute(library: &Library, stmt: SqlHandle) -> SqlReturn {
    let execute: Symbol<ExecuteFn> = unsafe { library.get(b"SQLExecute\0") }.expect("SQLExecute");
    unsafe { execute(stmt) }
}

fn param_data(library: &Library, stmt: SqlHandle, value: &mut *mut c_void) -> SqlReturn {
    let param: Symbol<ParamDataFn> =
        unsafe { library.get(b"SQLParamData\0") }.expect("SQLParamData");
    unsafe { param(stmt, value) }
}

fn put_data(library: &Library, stmt: SqlHandle, data: *mut c_void, length: isize) -> SqlReturn {
    let put: Symbol<PutDataFn> = unsafe { library.get(b"SQLPutData\0") }.expect("SQLPutData");
    unsafe { put(stmt, data, length) }
}

fn more_results(library: &Library, stmt: SqlHandle) -> SqlReturn {
    let more: Symbol<MoreResultsFn> =
        unsafe { library.get(b"SQLMoreResults\0") }.expect("SQLMoreResults");
    unsafe { more(stmt) }
}

fn free_stmt(library: &Library, stmt: SqlHandle, option: u16) -> SqlReturn {
    let free: Symbol<FreeStmtFn> = unsafe { library.get(b"SQLFreeStmt\0") }.expect("SQLFreeStmt");
    unsafe { free(stmt, option) }
}

fn close_cursor(library: &Library, stmt: SqlHandle) -> SqlReturn {
    let close: Symbol<CloseCursorFn> =
        unsafe { library.get(b"SQLCloseCursor\0") }.expect("SQLCloseCursor");
    unsafe { close(stmt) }
}

fn fetch_scroll(library: &Library, stmt: SqlHandle, orientation: i16, offset: isize) -> SqlReturn {
    let fetch: Symbol<FetchScrollFn> =
        unsafe { library.get(b"SQLFetchScroll\0") }.expect("SQLFetchScroll");
    unsafe { fetch(stmt, orientation, offset) }
}

fn extended_fetch(
    library: &Library,
    stmt: SqlHandle,
    orientation: u16,
    offset: isize,
    row_count: &mut usize,
    row_status: &mut u16,
) -> SqlReturn {
    let fetch: Symbol<ExtendedFetchFn> =
        unsafe { library.get(b"SQLExtendedFetch\0") }.expect("SQLExtendedFetch");
    unsafe { fetch(stmt, orientation, offset, row_count, row_status) }
}

fn set_pos(library: &Library, stmt: SqlHandle, row: usize, operation: u16, lock: u16) -> SqlReturn {
    let set: Symbol<SetPosFn> = unsafe { library.get(b"SQLSetPos\0") }.expect("SQLSetPos");
    unsafe { set(stmt, row, operation, lock) }
}

fn bulk_operations(library: &Library, stmt: SqlHandle, operation: u16) -> SqlReturn {
    let bulk: Symbol<BulkOperationsFn> =
        unsafe { library.get(b"SQLBulkOperations\0") }.expect("SQLBulkOperations");
    unsafe { bulk(stmt, operation) }
}

fn bind_col(
    library: &Library,
    stmt: SqlHandle,
    column: u16,
    target_type: i16,
    value: *mut c_void,
    buffer_length: isize,
    indicator: *mut isize,
) -> SqlReturn {
    let bind: Symbol<BindColFn> = unsafe { library.get(b"SQLBindCol\0") }.expect("SQLBindCol");
    unsafe { bind(stmt, column, target_type, value, buffer_length, indicator) }
}

fn bind_parameter(
    library: &Library,
    stmt: SqlHandle,
    parameter: u16,
    input_output: i16,
    value_type: i16,
    parameter_type: i16,
    column_size: usize,
    decimal_digits: i16,
    value: *mut c_void,
    buffer_length: isize,
    indicator: *mut isize,
) -> SqlReturn {
    let bind: Symbol<BindParameterFn> =
        unsafe { library.get(b"SQLBindParameter\0") }.expect("SQLBindParameter");
    unsafe {
        bind(
            stmt,
            parameter,
            input_output,
            value_type,
            parameter_type,
            column_size,
            decimal_digits,
            value,
            buffer_length,
            indicator,
        )
    }
}

fn get_data(
    library: &Library,
    stmt: SqlHandle,
    column: u16,
    target_type: i16,
    value: *mut c_void,
    buffer_length: isize,
    indicator: *mut isize,
) -> SqlReturn {
    let get: Symbol<GetDataFn> = unsafe { library.get(b"SQLGetData\0") }.expect("SQLGetData");
    unsafe { get(stmt, column, target_type, value, buffer_length, indicator) }
}

fn num_params(library: &Library, stmt: SqlHandle, count: &mut i16) -> SqlReturn {
    let num: Symbol<NumParamsFn> = unsafe { library.get(b"SQLNumParams\0") }.expect("SQLNumParams");
    unsafe { num(stmt, count) }
}

fn describe_param(
    library: &Library,
    stmt: SqlHandle,
    parameter: u16,
    data_type: &mut i16,
    column_size: &mut usize,
    decimal_digits: &mut i16,
    nullable: &mut i16,
) -> SqlReturn {
    let describe: Symbol<DescribeParamFn> =
        unsafe { library.get(b"SQLDescribeParam\0") }.expect("SQLDescribeParam");
    unsafe {
        describe(
            stmt,
            parameter,
            data_type,
            column_size,
            decimal_digits,
            nullable,
        )
    }
}

fn num_result_cols(library: &Library, stmt: SqlHandle, count: &mut i16) -> SqlReturn {
    let num: Symbol<NumResultColsFn> =
        unsafe { library.get(b"SQLNumResultCols\0") }.expect("SQLNumResultCols");
    unsafe { num(stmt, count) }
}

fn describe_col(
    library: &Library,
    stmt: SqlHandle,
    column: u16,
    name: *mut u8,
    buffer_length: i16,
    name_length: &mut i16,
    data_type: &mut i16,
    column_size: &mut usize,
    decimal_digits: &mut i16,
    nullable: &mut i16,
) -> SqlReturn {
    let describe: Symbol<DescribeColFn> =
        unsafe { library.get(b"SQLDescribeCol\0") }.expect("SQLDescribeCol");
    unsafe {
        describe(
            stmt,
            column,
            name,
            buffer_length,
            name_length,
            data_type,
            column_size,
            decimal_digits,
            nullable,
        )
    }
}

fn col_attribute(
    library: &Library,
    stmt: SqlHandle,
    column: u16,
    field: u16,
    character: *mut c_void,
    buffer_length: i16,
    string_length: &mut i16,
    numeric: &mut isize,
) -> SqlReturn {
    let attribute: Symbol<ColAttributeFn> =
        unsafe { library.get(b"SQLColAttribute\0") }.expect("SQLColAttribute");
    unsafe {
        attribute(
            stmt,
            column,
            field,
            character,
            buffer_length,
            string_length,
            numeric,
        )
    }
}

fn row_count(library: &Library, stmt: SqlHandle, count: &mut isize) -> SqlReturn {
    let row: Symbol<RowCountFn> = unsafe { library.get(b"SQLRowCount\0") }.expect("SQLRowCount");
    unsafe { row(stmt, count) }
}

fn get_type_info(library: &Library, stmt: SqlHandle, data_type: i16) -> SqlReturn {
    let get: Symbol<GetTypeInfoFn> =
        unsafe { library.get(b"SQLGetTypeInfo\0") }.expect("SQLGetTypeInfo");
    unsafe { get(stmt, data_type) }
}

fn tables(
    library: &Library,
    stmt: SqlHandle,
    catalog: *mut u8,
    catalog_len: i16,
    schema: *mut u8,
    schema_len: i16,
    table: *mut u8,
    table_len: i16,
    table_type: *mut u8,
    table_type_len: i16,
) -> SqlReturn {
    let call: Symbol<TablesFn> = unsafe { library.get(b"SQLTables\0") }.expect("SQLTables");
    unsafe {
        call(
            stmt,
            catalog,
            catalog_len,
            schema,
            schema_len,
            table,
            table_len,
            table_type,
            table_type_len,
        )
    }
}

fn columns(
    library: &Library,
    stmt: SqlHandle,
    catalog: *mut u8,
    catalog_len: i16,
    schema: *mut u8,
    schema_len: i16,
    table: *mut u8,
    table_len: i16,
    column: *mut u8,
    column_len: i16,
) -> SqlReturn {
    let call: Symbol<ColumnsFn> = unsafe { library.get(b"SQLColumns\0") }.expect("SQLColumns");
    unsafe {
        call(
            stmt,
            catalog,
            catalog_len,
            schema,
            schema_len,
            table,
            table_len,
            column,
            column_len,
        )
    }
}

fn column_privileges(
    library: &Library,
    stmt: SqlHandle,
    catalog: *mut u8,
    catalog_len: i16,
    schema: *mut u8,
    schema_len: i16,
    table: *mut u8,
    table_len: i16,
    column: *mut u8,
    column_len: i16,
) -> SqlReturn {
    let call: Symbol<ColumnPrivilegesFn> =
        unsafe { library.get(b"SQLColumnPrivileges\0") }.expect("SQLColumnPrivileges");
    unsafe {
        call(
            stmt,
            catalog,
            catalog_len,
            schema,
            schema_len,
            table,
            table_len,
            column,
            column_len,
        )
    }
}

fn primary_keys(
    library: &Library,
    stmt: SqlHandle,
    catalog: *mut u8,
    catalog_len: i16,
    schema: *mut u8,
    schema_len: i16,
    table: *mut u8,
    table_len: i16,
) -> SqlReturn {
    let call: Symbol<PrimaryKeysFn> =
        unsafe { library.get(b"SQLPrimaryKeys\0") }.expect("SQLPrimaryKeys");
    unsafe {
        call(
            stmt,
            catalog,
            catalog_len,
            schema,
            schema_len,
            table,
            table_len,
        )
    }
}

fn foreign_keys(
    library: &Library,
    stmt: SqlHandle,
    pk_catalog: *mut u8,
    pk_catalog_len: i16,
    pk_schema: *mut u8,
    pk_schema_len: i16,
    pk_table: *mut u8,
    pk_table_len: i16,
    fk_catalog: *mut u8,
    fk_catalog_len: i16,
    fk_schema: *mut u8,
    fk_schema_len: i16,
    fk_table: *mut u8,
    fk_table_len: i16,
) -> SqlReturn {
    let call: Symbol<ForeignKeysFn> =
        unsafe { library.get(b"SQLForeignKeys\0") }.expect("SQLForeignKeys");
    unsafe {
        call(
            stmt,
            pk_catalog,
            pk_catalog_len,
            pk_schema,
            pk_schema_len,
            pk_table,
            pk_table_len,
            fk_catalog,
            fk_catalog_len,
            fk_schema,
            fk_schema_len,
            fk_table,
            fk_table_len,
        )
    }
}

fn special_columns(
    library: &Library,
    stmt: SqlHandle,
    identifier_type: i16,
    catalog: *mut u8,
    catalog_len: i16,
    schema: *mut u8,
    schema_len: i16,
    table: *mut u8,
    table_len: i16,
    scope: i16,
    nullable: i16,
) -> SqlReturn {
    let call: Symbol<SpecialColumnsFn> =
        unsafe { library.get(b"SQLSpecialColumns\0") }.expect("SQLSpecialColumns");
    unsafe {
        call(
            stmt,
            identifier_type,
            catalog,
            catalog_len,
            schema,
            schema_len,
            table,
            table_len,
            scope,
            nullable,
        )
    }
}

fn statistics(
    library: &Library,
    stmt: SqlHandle,
    catalog: *mut u8,
    catalog_len: i16,
    schema: *mut u8,
    schema_len: i16,
    table: *mut u8,
    table_len: i16,
    unique: u16,
    reserved: u16,
) -> SqlReturn {
    let call: Symbol<StatisticsFn> =
        unsafe { library.get(b"SQLStatistics\0") }.expect("SQLStatistics");
    unsafe {
        call(
            stmt,
            catalog,
            catalog_len,
            schema,
            schema_len,
            table,
            table_len,
            unique,
            reserved,
        )
    }
}

fn procedures(
    library: &Library,
    stmt: SqlHandle,
    catalog: *mut u8,
    catalog_len: i16,
    schema: *mut u8,
    schema_len: i16,
    procedure: *mut u8,
    procedure_len: i16,
) -> SqlReturn {
    let call: Symbol<ProceduresFn> =
        unsafe { library.get(b"SQLProcedures\0") }.expect("SQLProcedures");
    unsafe {
        call(
            stmt,
            catalog,
            catalog_len,
            schema,
            schema_len,
            procedure,
            procedure_len,
        )
    }
}

fn procedure_columns(
    library: &Library,
    stmt: SqlHandle,
    catalog: *mut u8,
    catalog_len: i16,
    schema: *mut u8,
    schema_len: i16,
    procedure: *mut u8,
    procedure_len: i16,
    column: *mut u8,
    column_len: i16,
) -> SqlReturn {
    let call: Symbol<ProcedureColumnsFn> =
        unsafe { library.get(b"SQLProcedureColumns\0") }.expect("SQLProcedureColumns");
    unsafe {
        call(
            stmt,
            catalog,
            catalog_len,
            schema,
            schema_len,
            procedure,
            procedure_len,
            column,
            column_len,
        )
    }
}

fn table_privileges(
    library: &Library,
    stmt: SqlHandle,
    catalog: *mut u8,
    catalog_len: i16,
    schema: *mut u8,
    schema_len: i16,
    table: *mut u8,
    table_len: i16,
) -> SqlReturn {
    let call: Symbol<TablePrivilegesFn> =
        unsafe { library.get(b"SQLTablePrivileges\0") }.expect("SQLTablePrivileges");
    unsafe {
        call(
            stmt,
            catalog,
            catalog_len,
            schema,
            schema_len,
            table,
            table_len,
        )
    }
}

fn set_cursor_name(library: &Library, stmt: SqlHandle, name: &str) -> SqlReturn {
    let set: Symbol<SetCursorNameFn> =
        unsafe { library.get(b"SQLSetCursorName\0") }.expect("SQLSetCursorName");
    let mut name = ansi(name);
    unsafe { set(stmt, name.as_mut_ptr(), SQL_NTS_LEN) }
}

fn get_cursor_name(
    library: &Library,
    stmt: SqlHandle,
    name: &mut [u8],
    name_length: &mut i16,
) -> SqlReturn {
    let get: Symbol<GetCursorNameFn> =
        unsafe { library.get(b"SQLGetCursorName\0") }.expect("SQLGetCursorName");
    unsafe { get(stmt, name.as_mut_ptr(), name.len() as i16, name_length) }
}

fn copy_desc(library: &Library, source: SqlHandle, target: SqlHandle) -> SqlReturn {
    let copy: Symbol<CopyDescFn> = unsafe { library.get(b"SQLCopyDesc\0") }.expect("SQLCopyDesc");
    unsafe { copy(source, target) }
}

fn get_desc_field(
    library: &Library,
    desc: SqlHandle,
    rec: i16,
    field: u16,
    value: *mut c_void,
    buffer_length: i32,
    string_length: &mut i32,
) -> SqlReturn {
    let get: Symbol<GetDescFieldFn> =
        unsafe { library.get(b"SQLGetDescField\0") }.expect("SQLGetDescField");
    unsafe { get(desc, rec, field, value, buffer_length, string_length) }
}

fn get_desc_rec(
    library: &Library,
    desc: SqlHandle,
    rec: i16,
    name: *mut u8,
    buffer_length: i16,
    name_length: &mut i16,
    type_code: &mut i16,
    sub_type: &mut i16,
    length: &mut isize,
    precision: &mut i16,
    scale: &mut i16,
    nullable: &mut i16,
) -> SqlReturn {
    let get: Symbol<GetDescRecFn> =
        unsafe { library.get(b"SQLGetDescRec\0") }.expect("SQLGetDescRec");
    unsafe {
        get(
            desc,
            rec,
            name,
            buffer_length,
            name_length,
            type_code,
            sub_type,
            length,
            precision,
            scale,
            nullable,
        )
    }
}

fn set_desc_field(
    library: &Library,
    desc: SqlHandle,
    rec: i16,
    field: u16,
    value: *mut c_void,
    buffer_length: i32,
) -> SqlReturn {
    let set: Symbol<SetDescFieldFn> =
        unsafe { library.get(b"SQLSetDescField\0") }.expect("SQLSetDescField");
    unsafe { set(desc, rec, field, value, buffer_length) }
}

fn set_desc_rec(
    library: &Library,
    desc: SqlHandle,
    rec: i16,
    type_code: i16,
    sub_type: i16,
    length: isize,
    precision: i16,
    scale: i16,
    data: *mut c_void,
    string_length: *mut isize,
    indicator: *mut isize,
) -> SqlReturn {
    let set: Symbol<SetDescRecFn> =
        unsafe { library.get(b"SQLSetDescRec\0") }.expect("SQLSetDescRec");
    unsafe {
        set(
            desc,
            rec,
            type_code,
            sub_type,
            length,
            precision,
            scale,
            data,
            string_length,
            indicator,
        )
    }
}

fn alloc_env_fn(library: &Library) -> (SqlReturn, SqlHandle) {
    let alloc: Symbol<AllocEnvFn> = unsafe { library.get(b"SQLAllocEnv\0") }.expect("SQLAllocEnv");
    let mut env: SqlHandle = std::ptr::null_mut();
    let rc = unsafe { alloc(&mut env) };
    (rc, env)
}

fn free_env_fn(library: &Library, env: SqlHandle) -> SqlReturn {
    let free: Symbol<FreeEnvFn> = unsafe { library.get(b"SQLFreeEnv\0") }.expect("SQLFreeEnv");
    unsafe { free(env) }
}

fn alloc_connect_fn(library: &Library, env: SqlHandle) -> (SqlReturn, SqlHandle) {
    let alloc: Symbol<AllocConnectFn> =
        unsafe { library.get(b"SQLAllocConnect\0") }.expect("SQLAllocConnect");
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let rc = unsafe { alloc(env, &mut dbc) };
    (rc, dbc)
}

fn free_connect_fn(library: &Library, dbc: SqlHandle) -> SqlReturn {
    let free: Symbol<FreeConnectFn> =
        unsafe { library.get(b"SQLFreeConnect\0") }.expect("SQLFreeConnect");
    unsafe { free(dbc) }
}

#[test]
fn trace_is_off_by_default_and_creates_no_file() {
    let fixture = DriverConfigFixture::with_sidecar(&mock());
    let library = library();
    let fixture_before = dir_entries(fixture.dir());
    let dll_dir = dll_path().parent().expect("dll dir").to_path_buf();
    let dll_before = dir_entries(&dll_dir);

    let env = alloc_env(&library);
    assert_eq!(
        set_env_attr(
            &library,
            env,
            SQL_ATTR_ODBC_VERSION,
            SQL_OV_ODBC3 as *mut c_void,
            0
        ),
        SQL_SUCCESS
    );
    let dbc = alloc_dbc(&library, env);
    assert_eq!(connect_mock(&library, dbc), SQL_SUCCESS);
    let stmt = alloc_stmt(&library, dbc);
    assert_eq!(exec_direct(&library, stmt, "SELECT 1"), SQL_SUCCESS);
    assert_eq!(free_handle(&library, SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    assert_eq!(disconnect(&library, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(&library, SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(&library, SQL_HANDLE_ENV, env), SQL_SUCCESS);

    assert_eq!(dir_entries(fixture.dir()), fixture_before);
    assert_eq!(dir_entries(&dll_dir), dll_before);
}

#[test]
fn trace_file_enables_one_line_per_call() {
    let fixture = DriverConfigFixture::with_sidecar(&mock());
    let trace_path = fixture.dir().join("trace.log");
    fixture.set("TraceFile", &trace_path.display().to_string());
    let library = library();

    let env = alloc_env(&library);
    assert_eq!(
        set_env_attr(
            &library,
            env,
            SQL_ATTR_ODBC_VERSION,
            SQL_OV_ODBC3 as *mut c_void,
            0
        ),
        SQL_SUCCESS
    );
    let dbc = alloc_dbc(&library, env);
    assert_eq!(connect_mock(&library, dbc), SQL_SUCCESS);
    let stmt = alloc_stmt(&library, dbc);
    assert_eq!(exec_direct(&library, stmt, "SELECT 1"), SQL_SUCCESS);
    assert_eq!(free_handle(&library, SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    assert_eq!(disconnect(&library, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(&library, SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(&library, SQL_HANDLE_ENV, env), SQL_SUCCESS);

    let lines = trace_lines(&trace_path);
    assert_eq!(lines.len(), 10, "one line per call");
    for line in &lines {
        assert_line_format(line);
    }
    let env_token = handle_token(&lines[1], "env");
    let dbc_token = handle_token(&lines[3], "dbc");
    let stmt_token = handle_token(&lines[5], "stmt");
    assert_contains(
        &lines[0],
        " SQLAllocHandle handle=none:null args=[handle_type=1 output_handle=ptr] rc=SQL_SUCCESS sqlstate=-",
    );
    assert_contains(
        &lines[1],
        &format!(
            " SQLSetEnvAttr handle=env:{env_token} args=[attr=200 value=3] rc=SQL_SUCCESS sqlstate=-"
        ),
    );
    assert_contains(
        &lines[2],
        &format!(
            " SQLAllocHandle handle=env:{env_token} args=[handle_type=2 output_handle=ptr] rc=SQL_SUCCESS sqlstate=-"
        ),
    );
    assert_contains(
        &lines[3],
        &format!(
            " SQLConnect handle=dbc:{dbc_token} args=[server_name=\"mock\" user_name=\"u\" auth=***] rc=SQL_SUCCESS sqlstate=-"
        ),
    );
    assert_contains(
        &lines[4],
        &format!(
            " SQLAllocHandle handle=dbc:{dbc_token} args=[handle_type=3 output_handle=ptr] rc=SQL_SUCCESS sqlstate=-"
        ),
    );
    assert_contains(
        &lines[5],
        &format!(
            " SQLExecDirect handle=stmt:{stmt_token} args=[statement_text=\"SELECT 1\" text_length=-3] rc=SQL_SUCCESS sqlstate=-"
        ),
    );
    assert_contains(
        &lines[6],
        &format!(
            " SQLFreeHandle handle=stmt:{stmt_token} args=[handle_type=3] rc=SQL_SUCCESS sqlstate=-"
        ),
    );
    assert_contains(
        &lines[7],
        &format!(" SQLDisconnect handle=dbc:{dbc_token} args=[] rc=SQL_SUCCESS sqlstate=-"),
    );
    assert_contains(
        &lines[8],
        &format!(
            " SQLFreeHandle handle=dbc:{dbc_token} args=[handle_type=2] rc=SQL_SUCCESS sqlstate=-"
        ),
    );
    assert_contains(
        &lines[9],
        &format!(
            " SQLFreeHandle handle=env:{env_token} args=[handle_type=1] rc=SQL_SUCCESS sqlstate=-"
        ),
    );
}

#[test]
fn trace_file_relative_path_resolves_against_the_dll_directory() {
    let fixture = DriverConfigFixture::with_sidecar(&mock());
    let relative = format!("flex-odbc-relative-trace-{}.log", std::process::id());
    fixture.set("TraceFile", &relative);
    let library = library();
    let dll_dir = dll_path().parent().expect("dll dir").to_path_buf();
    let cwd = tempfile::tempdir().expect("cwd");
    let _cwd = CwdGuard::enter(cwd.path());

    let probe = dll_dir.join(format!("flex-odbc-write-probe-{}.tmp", std::process::id()));
    let writable = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&probe)
        .is_ok();
    if writable {
        drop(std::fs::remove_file(&probe));
    }

    let env = alloc_env(&library);
    assert_eq!(
        set_env_attr(
            &library,
            env,
            SQL_ATTR_ODBC_VERSION,
            SQL_OV_ODBC3 as *mut c_void,
            0
        ),
        SQL_SUCCESS
    );
    assert_eq!(free_handle(&library, SQL_HANDLE_ENV, env), SQL_SUCCESS);
    flush_trace();

    assert!(
        !cwd.path().join(&relative).exists(),
        "CWD is never the base"
    );
    let dll_trace = dll_dir.join(&relative);
    if writable {
        assert!(
            dll_trace.is_file(),
            "relative TraceFile resolves against the DLL directory"
        );
        assert_complete_lines(&dll_trace);
        drop(std::fs::remove_file(&dll_trace));
        drop(std::fs::remove_file(format!("{}.1", dll_trace.display())));
    } else {
        assert!(
            !dll_trace.exists(),
            "unwritable DLL directory leaves no trace file"
        );
    }
}

#[test]
fn trace_max_bytes_caps_and_rotates_the_file() {
    let fixture = DriverConfigFixture::with_sidecar(&mock());
    let trace_path = fixture.dir().join("trace.log");
    fixture.set("TraceFile", &trace_path.display().to_string());
    fixture.set("TraceMaxBytes", "1024");
    let library = library();

    let env = alloc_env(&library);
    assert_eq!(
        set_env_attr(
            &library,
            env,
            SQL_ATTR_ODBC_VERSION,
            SQL_OV_ODBC3 as *mut c_void,
            0
        ),
        SQL_SUCCESS
    );
    for _ in 0..20 {
        let mut value: usize = 0;
        let mut length: i32 = 0;
        let rc = get_env_attr(
            &library,
            env,
            SQL_ATTR_ODBC_VERSION,
            (&mut value as *mut usize).cast(),
            0,
            &mut length,
        );
        assert_eq!(rc, SQL_SUCCESS);
    }
    assert_eq!(free_handle(&library, SQL_HANDLE_ENV, env), SQL_SUCCESS);
    flush_trace();

    let backup = PathBuf::from(format!("{}.1", trace_path.display()));
    assert!(trace_path.is_file(), "active trace file exists");
    assert!(backup.is_file(), "rotation creates a single backup");
    let active = std::fs::metadata(&trace_path)
        .expect("active metadata")
        .len();
    let rotated = std::fs::metadata(&backup).expect("backup metadata").len();
    assert!(active <= 1024, "active file is capped: {active}");
    assert!(rotated <= 1024, "backup file is capped: {rotated}");
    assert!(active + rotated <= 2048, "total is bounded");
    assert!(!PathBuf::from(format!("{}.2", trace_path.display())).exists());
    assert_complete_lines(&trace_path);
    assert_complete_lines(&backup);
}

#[test]
fn trace_max_bytes_defaults_and_clamps() {
    // TraceMaxBytes=1 clamps to 1024 and caps a long line.
    let fixture = DriverConfigFixture::with_sidecar(&mock());
    let trace_path = fixture.dir().join("trace.log");
    fixture.set("TraceFile", &trace_path.display().to_string());
    fixture.set("TraceMaxBytes", "1");
    let library = library();

    let env = alloc_env(&library);
    assert_eq!(
        set_env_attr(
            &library,
            env,
            SQL_ATTR_ODBC_VERSION,
            SQL_OV_ODBC3 as *mut c_void,
            0
        ),
        SQL_SUCCESS
    );
    let dbc = alloc_dbc(&library, env);
    assert_eq!(connect_mock(&library, dbc), SQL_SUCCESS);
    let stmt = alloc_stmt(&library, dbc);
    let mut catalog = ansi(&"A".repeat(400));
    let mut schema = ansi(&"B".repeat(400));
    let mut table = ansi(&"C".repeat(400));
    let mut table_type = ansi(&"D".repeat(400));
    let rc = tables(
        &library,
        stmt,
        catalog.as_mut_ptr(),
        SQL_NTS_LEN,
        schema.as_mut_ptr(),
        SQL_NTS_LEN,
        table.as_mut_ptr(),
        SQL_NTS_LEN,
        table_type.as_mut_ptr(),
        SQL_NTS_LEN,
    );
    assert_eq!(rc, SQL_SUCCESS);
    assert_eq!(free_handle(&library, SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    assert_eq!(disconnect(&library, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(&library, SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(&library, SQL_HANDLE_ENV, env), SQL_SUCCESS);

    let backup = PathBuf::from(format!("{}.1", trace_path.display()));
    let active = read_trace(&trace_path);
    let rotated = read_trace(&backup);
    assert!(
        active.len() <= 1024,
        "clamped file is capped: {}",
        active.len()
    );
    assert!(
        rotated.len() <= 1024,
        "clamped backup is capped: {}",
        rotated.len()
    );
    let tables_line = active
        .lines()
        .chain(rotated.lines())
        .find(|line| line.contains(" SQLTables "))
        .expect("SQLTables line");
    assert!(
        tables_line.len() <= 1024,
        "capped line is at most 1024: {}",
        tables_line.len()
    );
    assert!(
        tables_line.ends_with("..."),
        "capped line ends with ellipsis"
    );
    for line in active.lines().chain(rotated.lines()) {
        assert!(line.len() <= 1024, "line is capped: {}", line.len());
    }
    drop(fixture);

    // TraceMaxBytes=not-a-number uses the default (10 MiB), not the 1024 clamp.
    let fixture = DriverConfigFixture::with_sidecar(&mock());
    let trace_path = fixture.dir().join("trace.log");
    fixture.set("TraceFile", &trace_path.display().to_string());
    fixture.set("TraceMaxBytes", "not-a-number");
    let library = common::library();

    let env = alloc_env(&library);
    assert_eq!(
        set_env_attr(
            &library,
            env,
            SQL_ATTR_ODBC_VERSION,
            SQL_OV_ODBC3 as *mut c_void,
            0
        ),
        SQL_SUCCESS
    );
    let dbc = alloc_dbc(&library, env);
    assert_eq!(connect_mock(&library, dbc), SQL_SUCCESS);
    let stmt = alloc_stmt(&library, dbc);
    let mut catalog = ansi(&"A".repeat(400));
    let mut schema = ansi(&"B".repeat(400));
    let mut table = ansi(&"C".repeat(400));
    let mut table_type = ansi(&"D".repeat(400));
    let rc = tables(
        &library,
        stmt,
        catalog.as_mut_ptr(),
        SQL_NTS_LEN,
        schema.as_mut_ptr(),
        SQL_NTS_LEN,
        table.as_mut_ptr(),
        SQL_NTS_LEN,
        table_type.as_mut_ptr(),
        SQL_NTS_LEN,
    );
    assert_eq!(rc, SQL_SUCCESS);
    assert_eq!(free_handle(&library, SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    assert_eq!(disconnect(&library, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(&library, SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(&library, SQL_HANDLE_ENV, env), SQL_SUCCESS);

    let lines = trace_lines(&trace_path);
    let tables_line = lines
        .iter()
        .find(|line| line.contains(" SQLTables "))
        .expect("SQLTables line");
    assert!(
        tables_line.len() > 1024,
        "default max bytes does not clamp at 1024: {}",
        tables_line.len()
    );
    assert!(
        tables_line.len() <= 4096,
        "line is bounded by 4096: {}",
        tables_line.len()
    );
}

#[test]
fn trace_redacts_connection_string_secrets_and_malformed_strings() {
    let fixture = DriverConfigFixture::with_sidecar(&mock());
    let trace_path = fixture.dir().join("trace.log");
    fixture.set("TraceFile", &trace_path.display().to_string());
    let library = library();

    let env = alloc_env(&library);
    assert_eq!(
        set_env_attr(
            &library,
            env,
            SQL_ATTR_ODBC_VERSION,
            SQL_OV_ODBC3 as *mut c_void,
            0
        ),
        SQL_SUCCESS
    );

    let dbc = alloc_dbc(&library, env);
    // The OAuth2 key selects the OAuth2 family without a token, so the connect
    // itself fails IM001; the trace line still carries the redacted string.
    let _ = driver_connect(
        &library,
        dbc,
        "DRIVER=flex-odbc;UID=u;PWD=SENTINEL_PWD;OAuth2ClientSecret=SENTINEL_SECRET;CertificatePassword=SENTINEL_CERT;DATABASE=db",
    );
    let line = trace_lines(&trace_path).pop().expect("connect line");
    assert_contains(&line, "PWD=***");
    assert_contains(&line, "OAuth2ClientSecret=***");
    assert_contains(&line, "CertificatePassword=***");
    assert_contains(&line, "UID=u");
    assert_contains(&line, "DATABASE=db");
    assert_not_contains(&line, "SENTINEL_PWD");
    assert_not_contains(&line, "SENTINEL_SECRET");
    assert_not_contains(&line, "SENTINEL_CERT");
    // The failed connect left the DBC closed; free it without disconnecting.
    assert_eq!(free_handle(&library, SQL_HANDLE_DBC, dbc), SQL_SUCCESS);

    let dbc = alloc_dbc(&library, env);
    let rc = driver_connect(
        &library,
        dbc,
        "PWD=SENTINEL_MALFORMED;UID=u;PWD={unterminated",
    );
    assert_eq!(rc, SQL_SUCCESS);
    let line = trace_lines(&trace_path).pop().expect("malformed line");
    assert_contains(&line, "in_connection_string=\"<unparseable>\"");
    assert_not_contains(&line, "SENTINEL_MALFORMED");
    assert_eq!(disconnect(&library, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(&library, SQL_HANDLE_DBC, dbc), SQL_SUCCESS);

    let dbc = alloc_dbc(&library, env);
    let connect_w: Symbol<DriverConnectWFn> =
        unsafe { library.get(b"SQLDriverConnectW\0") }.expect("SQLDriverConnectW");
    let mut input = wide(
        "DRIVER=flex-odbc;UID=u;PWD=SENTINEL_PWD_W;OAuth2ClientSecret=SENTINEL_SECRET_W;CertificatePassword=SENTINEL_CERT_W;DATABASE=db",
    );
    let mut output = [0u16; 128];
    let mut output_length: i16 = 0;
    let _ = unsafe {
        connect_w(
            dbc,
            std::ptr::null_mut(),
            input.as_mut_ptr(),
            SQL_NTS_LEN,
            output.as_mut_ptr(),
            output.len() as i16,
            &mut output_length,
            SQL_DRIVER_NOPROMPT,
        )
    };
    let line = trace_lines(&trace_path).pop().expect("wide connect line");
    assert_contains(&line, "PWD=***");
    assert_contains(&line, "OAuth2ClientSecret=***");
    assert_contains(&line, "CertificatePassword=***");
    assert_contains(&line, "UID=u");
    assert_contains(&line, "DATABASE=db");
    assert_not_contains(&line, "SENTINEL_PWD_W");
    assert_not_contains(&line, "SENTINEL_SECRET_W");
    assert_not_contains(&line, "SENTINEL_CERT_W");
    assert_eq!(free_handle(&library, SQL_HANDLE_DBC, dbc), SQL_SUCCESS);

    let dbc = alloc_dbc(&library, env);
    let mut input = wide("PWD=SENTINEL_MALFORMED_W;UID=u;PWD={unterminated");
    let mut output = [0u16; 128];
    let mut output_length: i16 = 0;
    let rc = unsafe {
        connect_w(
            dbc,
            std::ptr::null_mut(),
            input.as_mut_ptr(),
            SQL_NTS_LEN,
            output.as_mut_ptr(),
            output.len() as i16,
            &mut output_length,
            SQL_DRIVER_NOPROMPT,
        )
    };
    assert_eq!(rc, SQL_SUCCESS);
    let line = trace_lines(&trace_path).pop().expect("wide malformed line");
    assert_contains(&line, "in_connection_string=\"<unparseable>\"");
    assert_not_contains(&line, "SENTINEL_MALFORMED_W");
    assert_eq!(disconnect(&library, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(&library, SQL_HANDLE_DBC, dbc), SQL_SUCCESS);

    assert_eq!(free_handle(&library, SQL_HANDLE_ENV, env), SQL_SUCCESS);
}

#[test]
fn trace_redacts_sql_connect_authentication() {
    let fixture = DriverConfigFixture::with_sidecar(&mock());
    let trace_path = fixture.dir().join("trace.log");
    fixture.set("TraceFile", &trace_path.display().to_string());
    let library = library();

    let env = alloc_env(&library);
    assert_eq!(
        set_env_attr(
            &library,
            env,
            SQL_ATTR_ODBC_VERSION,
            SQL_OV_ODBC3 as *mut c_void,
            0
        ),
        SQL_SUCCESS
    );

    let dbc = alloc_dbc(&library, env);
    assert_eq!(
        sql_connect(&library, dbc, "u", "AUTH_SENTINEL"),
        SQL_SUCCESS
    );
    let line = trace_lines(&trace_path).pop().expect("connect line");
    assert_contains(&line, "auth=***");
    assert_not_contains(&line, "AUTH_SENTINEL");
    assert_eq!(disconnect(&library, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(&library, SQL_HANDLE_DBC, dbc), SQL_SUCCESS);

    let dbc = alloc_dbc(&library, env);
    let connect: Symbol<ConnectFn> = unsafe { library.get(b"SQLConnect\0") }.expect("SQLConnect");
    let mut server = ansi("mock");
    let mut user = ansi("u");
    let rc = unsafe {
        connect(
            dbc,
            server.as_mut_ptr(),
            SQL_NTS_LEN,
            user.as_mut_ptr(),
            SQL_NTS_LEN,
            std::ptr::null_mut(),
            0,
        )
    };
    assert_eq!(rc, SQL_SUCCESS);
    let line = trace_lines(&trace_path).pop().expect("null auth line");
    assert_contains(&line, "auth=null");
    assert_eq!(disconnect(&library, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(&library, SQL_HANDLE_DBC, dbc), SQL_SUCCESS);

    let dbc = alloc_dbc(&library, env);
    let connect_w: Symbol<ConnectWFn> =
        unsafe { library.get(b"SQLConnectW\0") }.expect("SQLConnectW");
    let mut server = wide("mock");
    let mut user = wide("u");
    let mut password = wide("AUTH_SENTINEL_W");
    let rc = unsafe {
        connect_w(
            dbc,
            server.as_mut_ptr(),
            SQL_NTS_LEN,
            user.as_mut_ptr(),
            SQL_NTS_LEN,
            password.as_mut_ptr(),
            SQL_NTS_LEN,
        )
    };
    assert_eq!(rc, SQL_SUCCESS);
    let line = trace_lines(&trace_path).pop().expect("wide connect line");
    assert_contains(&line, "auth=***");
    assert_not_contains(&line, "AUTH_SENTINEL_W");
    assert_eq!(disconnect(&library, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(&library, SQL_HANDLE_DBC, dbc), SQL_SUCCESS);

    let dbc = alloc_dbc(&library, env);
    let mut server = wide("mock");
    let mut user = wide("u");
    let rc = unsafe {
        connect_w(
            dbc,
            server.as_mut_ptr(),
            SQL_NTS_LEN,
            user.as_mut_ptr(),
            SQL_NTS_LEN,
            std::ptr::null_mut(),
            0,
        )
    };
    assert_eq!(rc, SQL_SUCCESS);
    let line = trace_lines(&trace_path).pop().expect("wide null auth line");
    assert_contains(&line, "auth=null");
    assert_eq!(disconnect(&library, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(&library, SQL_HANDLE_DBC, dbc), SQL_SUCCESS);

    assert_eq!(free_handle(&library, SQL_HANDLE_ENV, env), SQL_SUCCESS);
}

#[test]
fn trace_never_logs_bound_values_put_data_or_output_buffers() {
    let fixture = DriverConfigFixture::with_sidecar(&mock());
    let trace_path = fixture.dir().join("trace.log");
    fixture.set("TraceFile", &trace_path.display().to_string());
    let library = library();

    let env = alloc_env(&library);
    assert_eq!(
        set_env_attr(
            &library,
            env,
            SQL_ATTR_ODBC_VERSION,
            SQL_OV_ODBC3 as *mut c_void,
            0
        ),
        SQL_SUCCESS
    );
    let dbc = alloc_dbc(&library, env);
    assert_eq!(connect_mock(&library, dbc), SQL_SUCCESS);
    let stmt = alloc_stmt(&library, dbc);

    let mut value = b"BOUND_VALUE_SENTINEL\0".to_vec();
    let mut indicator: isize = 10;
    assert_eq!(
        bind_parameter(
            &library,
            stmt,
            1,
            SQL_PARAM_INPUT,
            SQL_C_CHAR,
            SQL_VARCHAR,
            10,
            0,
            value.as_mut_ptr().cast(),
            10,
            &mut indicator,
        ),
        SQL_SUCCESS
    );
    let line = trace_lines(&trace_path).pop().expect("bind line");
    assert_contains(&line, "value=ptr");
    assert_contains(&line, "indicator=ptr");
    assert_not_contains(&line, "BOUND_VALUE_SENTINEL");

    let stmt2 = alloc_stmt(&library, dbc);
    let token = 7usize as *mut c_void;
    let mut indicator: isize = SQL_DATA_AT_EXEC;
    assert_eq!(
        bind_parameter(
            &library,
            stmt2,
            1,
            SQL_PARAM_INPUT,
            SQL_C_CHAR,
            SQL_VARCHAR,
            64,
            0,
            token,
            0,
            &mut indicator,
        ),
        SQL_SUCCESS
    );
    assert_eq!(
        exec_direct(
            &library,
            stmt2,
            "select name from customers where customer_id = ?"
        ),
        SQL_NEED_DATA
    );
    let mut reported: *mut c_void = std::ptr::null_mut();
    assert_eq!(param_data(&library, stmt2, &mut reported), SQL_NEED_DATA);
    let mut data = b"PUT_DATA_SENTINEL\0".to_vec();
    assert_eq!(
        put_data(&library, stmt2, data.as_mut_ptr().cast(), 17),
        SQL_SUCCESS
    );
    let line = trace_lines(&trace_path).pop().expect("put data line");
    assert_contains(&line, "data=ptr");
    assert_contains(&line, "length=17");
    assert_not_contains(&line, "PUT_DATA_SENTINEL");
    let _ = param_data(&library, stmt2, &mut reported);
    assert_eq!(free_handle(&library, SQL_HANDLE_STMT, stmt2), SQL_SUCCESS);

    let mut info_buf = vec![b'X'; 64];
    info_buf[..16].copy_from_slice(b"GETINFO_SENTINEL");
    let mut info_len: i16 = 0;
    let rc = get_info(
        &library,
        dbc,
        19999,
        info_buf.as_mut_ptr().cast(),
        info_buf.len() as i16,
        &mut info_len,
    );
    assert_eq!(rc, SQL_ERROR);
    let line = trace_lines(&trace_path).pop().expect("get info line");
    assert_contains(&line, "info_value=ptr");
    assert_not_contains(&line, "GETINFO_SENTINEL");

    let stmt3 = alloc_stmt(&library, dbc);
    let mut data_buf = vec![b'X'; 64];
    data_buf[..16].copy_from_slice(b"GETDATA_SENTINEL");
    let mut indicator: isize = 0;
    let rc = get_data(
        &library,
        stmt3,
        1,
        SQL_C_CHAR,
        data_buf.as_mut_ptr().cast(),
        data_buf.len() as isize,
        &mut indicator,
    );
    assert_eq!(rc, SQL_ERROR);
    let line = trace_lines(&trace_path).pop().expect("get data line");
    assert_contains(&line, "target_value=ptr");
    assert_not_contains(&line, "GETDATA_SENTINEL");
    assert_eq!(free_handle(&library, SQL_HANDLE_STMT, stmt3), SQL_SUCCESS);

    let stmt4 = alloc_stmt(&library, dbc);
    let mut name_buf = vec![b'X'; 64];
    name_buf[..17].copy_from_slice(b"DESCRIBE_SENTINEL");
    let mut name_len: i16 = 0;
    let mut data_type: i16 = 0;
    let mut column_size: usize = 0;
    let mut decimal_digits: i16 = 0;
    let mut nullable: i16 = 0;
    let rc = describe_col(
        &library,
        stmt4,
        1,
        name_buf.as_mut_ptr(),
        name_buf.len() as i16,
        &mut name_len,
        &mut data_type,
        &mut column_size,
        &mut decimal_digits,
        &mut nullable,
    );
    assert_eq!(rc, SQL_ERROR);
    let line = trace_lines(&trace_path).pop().expect("describe col line");
    assert_contains(&line, "column_name=ptr");
    assert_not_contains(&line, "DESCRIBE_SENTINEL");
    assert_eq!(free_handle(&library, SQL_HANDLE_STMT, stmt4), SQL_SUCCESS);

    assert_eq!(free_handle(&library, SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    assert_eq!(disconnect(&library, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(&library, SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(&library, SQL_HANDLE_ENV, env), SQL_SUCCESS);
}

#[test]
fn trace_never_logs_diagnostic_message_text() {
    let fixture = DriverConfigFixture::with_sidecar(&mock());
    let trace_path = fixture.dir().join("trace.log");
    fixture.set("TraceFile", &trace_path.display().to_string());
    let env_guard = EnvGuard::new();
    env_guard.set("MOCK_SIDECAR_MODE", "exec-fail");
    env_guard.set("MOCK_SIDECAR_SQLSTATE", "42000");
    env_guard.set("MOCK_SIDECAR_MESSAGE", "DIAG_MESSAGE_SENTINEL");
    let library = library();

    let env = alloc_env(&library);
    assert_eq!(
        set_env_attr(
            &library,
            env,
            SQL_ATTR_ODBC_VERSION,
            SQL_OV_ODBC3 as *mut c_void,
            0
        ),
        SQL_SUCCESS
    );
    let dbc = alloc_dbc(&library, env);
    assert_eq!(connect_mock(&library, dbc), SQL_SUCCESS);
    let stmt = alloc_stmt(&library, dbc);
    assert_eq!(exec_direct(&library, stmt, "SELECT 1"), SQL_ERROR);
    let line = trace_lines(&trace_path).pop().expect("exec line");
    assert_contains(&line, "sqlstate=42000");
    assert_not_contains(&line, "DIAG_MESSAGE_SENTINEL");

    let message = diag_message(&library, SQL_HANDLE_STMT, stmt);
    assert_contains(&message, "DIAG_MESSAGE_SENTINEL");

    let mut state = [0u8; 6];
    let mut native: i32 = 0;
    let mut msg = [0u8; 128];
    let mut text_len: i16 = 0;
    let rc = get_diag_rec(
        &library,
        SQL_HANDLE_STMT,
        stmt,
        1,
        state.as_mut_ptr(),
        &mut native,
        msg.as_mut_ptr(),
        msg.len() as i16,
        &mut text_len,
    );
    assert_eq!(rc, SQL_SUCCESS);
    let line = trace_lines(&trace_path).pop().expect("diag rec line");
    assert_not_contains(&line, "DIAG_MESSAGE_SENTINEL");

    assert_eq!(free_handle(&library, SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    assert_eq!(disconnect(&library, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(&library, SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(&library, SQL_HANDLE_ENV, env), SQL_SUCCESS);
}

#[test]
fn trace_logs_statement_text_as_supplied() {
    let fixture = DriverConfigFixture::with_sidecar(&mock());
    let trace_path = fixture.dir().join("trace.log");
    fixture.set("TraceFile", &trace_path.display().to_string());
    let library = library();

    let env = alloc_env(&library);
    assert_eq!(
        set_env_attr(
            &library,
            env,
            SQL_ATTR_ODBC_VERSION,
            SQL_OV_ODBC3 as *mut c_void,
            0
        ),
        SQL_SUCCESS
    );
    let dbc = alloc_dbc(&library, env);
    assert_eq!(connect_mock(&library, dbc), SQL_SUCCESS);
    let stmt = alloc_stmt(&library, dbc);
    let sql = "CREATE LOGIN u WITH PASSWORD = 'DDL_PASSWORD_SENTINEL'\n\t\"";
    let _ = exec_direct(&library, stmt, sql);
    let line = trace_lines(&trace_path).pop().expect("ddl line");
    assert_contains(
        &line,
        "statement_text=\"CREATE LOGIN u WITH PASSWORD = 'DDL_PASSWORD_SENTINEL'\\n\\t\\\"\"",
    );
    assert_contains(&line, "DDL_PASSWORD_SENTINEL");
    assert_eq!(free_handle(&library, SQL_HANDLE_STMT, stmt), SQL_SUCCESS);

    let stmt2 = alloc_stmt(&library, dbc);
    let long_sql = format!("SELECT '{}'", "A".repeat(600));
    let _ = exec_direct(&library, stmt2, &long_sql);
    let line = trace_lines(&trace_path).pop().expect("long line");
    assert_contains(&line, "...");
    assert_not_contains(&line, &"A".repeat(600));
    assert!(line.len() <= 4096, "line is bounded: {}", line.len());
    assert_eq!(free_handle(&library, SQL_HANDLE_STMT, stmt2), SQL_SUCCESS);

    assert_eq!(disconnect(&library, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(&library, SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(&library, SQL_HANDLE_ENV, env), SQL_SUCCESS);
}

#[test]
fn trace_logs_return_code_and_sqlstate_for_success_warning_error_no_data_need_data() {
    let fixture = DriverConfigFixture::with_sidecar(&mock());
    let trace_path = fixture.dir().join("trace.log");
    fixture.set("TraceFile", &trace_path.display().to_string());
    let library = library();

    let env = alloc_env(&library);
    assert_eq!(
        set_env_attr(
            &library,
            env,
            SQL_ATTR_ODBC_VERSION,
            SQL_OV_ODBC3 as *mut c_void,
            0
        ),
        SQL_SUCCESS
    );
    let dbc = alloc_dbc(&library, env);
    assert_eq!(connect_mock(&library, dbc), SQL_SUCCESS);
    let stmt = alloc_stmt(&library, dbc);

    assert_eq!(
        set_env_attr(
            &library,
            env,
            SQL_ATTR_OUTPUT_NTS,
            std::ptr::dangling_mut::<c_void>(),
            0
        ),
        SQL_SUCCESS
    );
    let line = trace_lines(&trace_path).pop().expect("success line");
    assert_contains(&line, "rc=SQL_SUCCESS sqlstate=-");

    let mut info = [0u8; 4];
    let mut info_len: i16 = 0;
    let rc = get_info(
        &library,
        dbc,
        SQL_DRIVER_NAME,
        info.as_mut_ptr().cast(),
        info.len() as i16,
        &mut info_len,
    );
    assert_eq!(rc, SQL_SUCCESS_WITH_INFO);
    let line = trace_lines(&trace_path).pop().expect("warning line");
    assert_contains(&line, "rc=SQL_SUCCESS_WITH_INFO sqlstate=01004");

    let rc = unsafe {
        let exec: Symbol<ExecDirectFn> = library.get(b"SQLExecDirect\0").expect("SQLExecDirect");
        exec(stmt, std::ptr::null_mut(), 0)
    };
    assert_eq!(rc, SQL_ERROR);
    let line = trace_lines(&trace_path).pop().expect("error line");
    assert_contains(&line, "rc=SQL_ERROR sqlstate=HY009");

    assert_eq!(exec_direct(&library, stmt, "SELECT 1"), SQL_SUCCESS);
    for _ in 0..6 {
        assert_eq!(fetch(&library, stmt), SQL_SUCCESS);
    }
    assert_eq!(fetch(&library, stmt), SQL_NO_DATA);
    let line = trace_lines(&trace_path).pop().expect("no data line");
    assert_contains(&line, "rc=SQL_NO_DATA sqlstate=-");

    let stmt2 = alloc_stmt(&library, dbc);
    let token = 7usize as *mut c_void;
    let mut indicator: isize = SQL_DATA_AT_EXEC;
    assert_eq!(
        bind_parameter(
            &library,
            stmt2,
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
    assert_eq!(
        exec_direct(
            &library,
            stmt2,
            "select name from customers where customer_id = ?"
        ),
        SQL_NEED_DATA
    );
    let line = trace_lines(&trace_path).pop().expect("need data line");
    assert_contains(&line, "rc=SQL_NEED_DATA sqlstate=-");
    assert_eq!(cancel(&library, stmt2), SQL_SUCCESS);
    assert_eq!(free_handle(&library, SQL_HANDLE_STMT, stmt2), SQL_SUCCESS);

    assert_eq!(free_handle(&library, SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    assert_eq!(disconnect(&library, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(&library, SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(&library, SQL_HANDLE_ENV, env), SQL_SUCCESS);
}

#[test]
fn trace_alloc_handle_env_and_free_handle_env_capture_order() {
    let fixture = DriverConfigFixture::with_sidecar(&mock());
    let trace_path = fixture.dir().join("trace.log");
    fixture.set("TraceFile", &trace_path.display().to_string());
    let library = library();

    let mut env: SqlHandle = std::ptr::null_mut();
    assert_eq!(
        alloc_handle(&library, SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
        SQL_SUCCESS
    );
    let lines = trace_lines(&trace_path);
    assert_eq!(lines.len(), 1);
    assert_contains(
        &lines[0],
        " SQLAllocHandle handle=none:null args=[handle_type=1 output_handle=ptr] rc=SQL_SUCCESS sqlstate=-",
    );

    let mut dbc: SqlHandle = std::ptr::null_mut();
    assert_eq!(
        alloc_handle(&library, SQL_HANDLE_DBC, env, &mut dbc),
        SQL_SUCCESS
    );
    let lines = trace_lines(&trace_path);
    assert_eq!(lines.len(), 2);
    let env_token = handle_token(&lines[1], "env");
    assert_contains(
        &lines[1],
        &format!(
            " SQLAllocHandle handle=env:{env_token} args=[handle_type=2 output_handle=ptr] rc=SQL_SUCCESS sqlstate=-"
        ),
    );

    assert_eq!(free_handle(&library, SQL_HANDLE_ENV, env), SQL_ERROR);
    let lines = trace_lines(&trace_path);
    assert_eq!(lines.len(), 3);
    assert_contains(
        &lines[2],
        &format!(
            " SQLFreeHandle handle=env:{env_token} args=[handle_type=1] rc=SQL_ERROR sqlstate=HY010"
        ),
    );

    assert_eq!(free_handle(&library, SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    let lines = trace_lines(&trace_path);
    assert_eq!(lines.len(), 4);
    let dbc_token = handle_token(&lines[3], "dbc");
    assert_contains(
        &lines[3],
        &format!(
            " SQLFreeHandle handle=dbc:{dbc_token} args=[handle_type=2] rc=SQL_SUCCESS sqlstate=-"
        ),
    );

    assert_eq!(free_handle(&library, SQL_HANDLE_ENV, env), SQL_SUCCESS);
    let lines = trace_lines(&trace_path);
    assert_eq!(lines.len(), 5);
    // Free calls do not clear diagnostics, so the earlier failed free's HY010
    // record is still on the environment.
    assert_contains(
        &lines[4],
        &format!(
            " SQLFreeHandle handle=env:{env_token} args=[handle_type=1] rc=SQL_SUCCESS sqlstate=HY010"
        ),
    );
    assert!(lines[0].contains(" SQLAllocHandle "));
    assert!(lines[4].contains(" SQLFreeHandle "));

    assert_eq!(
        set_env_attr(
            &library,
            env,
            SQL_ATTR_ODBC_VERSION,
            SQL_OV_ODBC3 as *mut c_void,
            0
        ),
        SQL_INVALID_HANDLE
    );
    assert_eq!(
        trace_lines(&trace_path).len(),
        5,
        "freed handle is not traced"
    );
}

#[test]
fn trace_alloc_handle_env_host_only_after_loaded_config_is_traced() {
    // The configuration loads (a token file is named) but `grpc_client_plan`
    // fails reading the missing material, so the environment is host-only with
    // IM001 and the trace configuration stays installed.
    let fixture = DriverConfigFixture::new();
    fixture.set("ProtocolType", "protobuf");
    fixture.set("TransportEndpoint", "https://127.0.0.1:1");
    fixture.set("TransportTokenFile", "missing-token-file");
    let trace_path = fixture.dir().join("trace.log");
    fixture.set("TraceFile", &trace_path.display().to_string());
    let library = library();

    let mut env: SqlHandle = std::ptr::null_mut();
    assert_eq!(
        alloc_handle(&library, SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
        SQL_SUCCESS
    );
    let lines = trace_lines(&trace_path);
    assert_eq!(lines.len(), 1);
    assert_contains(
        &lines[0],
        " SQLAllocHandle handle=none:null args=[handle_type=1 output_handle=ptr] rc=SQL_SUCCESS sqlstate=-",
    );

    let mut dbc: SqlHandle = std::ptr::null_mut();
    assert_eq!(
        alloc_handle(&library, SQL_HANDLE_DBC, env, &mut dbc),
        SQL_SUCCESS
    );
    let lines = trace_lines(&trace_path);
    assert_eq!(lines.len(), 2);
    let env_token = handle_token(&lines[1], "env");
    assert_contains(
        &lines[1],
        &format!(
            " SQLAllocHandle handle=env:{env_token} args=[handle_type=2 output_handle=ptr] rc=SQL_SUCCESS sqlstate=-"
        ),
    );

    assert_eq!(connect_mock(&library, dbc), SQL_ERROR);
    let lines = trace_lines(&trace_path);
    assert_eq!(lines.len(), 3);
    let dbc_token = handle_token(&lines[2], "dbc");
    assert_contains(
        &lines[2],
        &format!(
            " SQLConnect handle=dbc:{dbc_token} args=[server_name=\"mock\" user_name=\"u\" auth=***] rc=SQL_ERROR sqlstate=IM001"
        ),
    );

    assert_eq!(free_handle(&library, SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(&library, SQL_HANDLE_ENV, env), SQL_SUCCESS);
}

#[test]
fn trace_driver_config_load_failure_is_not_traced() {
    // Missing connection values: load fails with IM002.
    let fixture = DriverConfigFixture::new();
    let trace_path = fixture.dir().join("trace.log");
    fixture.set("TraceFile", &trace_path.display().to_string());
    let library = library();

    let mut env: SqlHandle = std::ptr::null_mut();
    assert_eq!(
        alloc_handle(&library, SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
        SQL_SUCCESS
    );
    assert!(
        !trace_path.exists(),
        "load failure installs no trace config"
    );
    let mut dbc: SqlHandle = std::ptr::null_mut();
    assert_eq!(
        alloc_handle(&library, SQL_HANDLE_DBC, env, &mut dbc),
        SQL_SUCCESS
    );
    assert_eq!(connect_mock(&library, dbc), SQL_ERROR);
    assert_eq!(diag_state(&library, SQL_HANDLE_DBC, dbc), "IM002");
    assert!(!trace_path.exists(), "IM002 connect is not traced");
    assert_eq!(free_handle(&library, SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(&library, SQL_HANDLE_ENV, env), SQL_SUCCESS);
    drop(fixture);

    // Present but unusable configuration: load fails with IM001.
    let fixture = DriverConfigFixture::new();
    let trace_path = fixture.dir().join("trace.log");
    fixture.set("TraceFile", &trace_path.display().to_string());
    fixture.set("ProtocolType", "protobuf");
    let library = common::library();

    let mut env: SqlHandle = std::ptr::null_mut();
    assert_eq!(
        alloc_handle(&library, SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
        SQL_SUCCESS
    );
    assert!(
        !trace_path.exists(),
        "load failure installs no trace config"
    );
    let mut dbc: SqlHandle = std::ptr::null_mut();
    assert_eq!(
        alloc_handle(&library, SQL_HANDLE_DBC, env, &mut dbc),
        SQL_SUCCESS
    );
    assert_eq!(connect_mock(&library, dbc), SQL_ERROR);
    assert_eq!(diag_state(&library, SQL_HANDLE_DBC, dbc), "IM001");
    assert!(!trace_path.exists(), "IM001 connect is not traced");
    assert_eq!(free_handle(&library, SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(&library, SQL_HANDLE_ENV, env), SQL_SUCCESS);
}

#[test]
fn trace_launch_failure_rollback_is_not_traced() {
    let (_temp, cmd) = copy_cmd();
    let fixture = DriverConfigFixture::launch_mode(&cmd, "/c more >nul & exit /b 7 & rem");
    let trace_path = fixture.dir().join("call-trace.log");
    fixture.set("TraceFile", &trace_path.display().to_string());
    let env_guard = EnvGuard::new();
    let warn_path = fixture.dir().join("warn.log");
    env_guard.set("FLEX_ODBC_TRACE_FILE", warn_path.display().to_string());
    let library = library();

    let mut env: SqlHandle = std::ptr::null_mut();
    let rc = alloc_handle(&library, SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env);
    assert_eq!(rc, SQL_ERROR);
    assert!(env.is_null());
    assert!(
        !trace_path.exists(),
        "launch failure rollback is not traced"
    );
    let warning = read_trace(&warn_path);
    assert_contains(&warning, "flex-odbc: launched sidecar failed:");
    assert_contains(&warning, "SQLAllocHandle(ENV) failed:");
}

#[test]
fn trace_invalid_handle_calls_are_not_traced() {
    let fixture = DriverConfigFixture::with_sidecar(&mock());
    let trace_path = fixture.dir().join("trace.log");
    fixture.set("TraceFile", &trace_path.display().to_string());
    let library = library();

    let env = alloc_env(&library);
    assert_eq!(
        set_env_attr(
            &library,
            env,
            SQL_ATTR_ODBC_VERSION,
            SQL_OV_ODBC3 as *mut c_void,
            0
        ),
        SQL_SUCCESS
    );
    let dbc = alloc_dbc(&library, env);
    assert_eq!(connect_mock(&library, dbc), SQL_SUCCESS);
    let stmt = alloc_stmt(&library, dbc);
    let before = trace_lines(&trace_path).len();

    let bogus = 0xDEAD_BEEFusize as SqlHandle;
    assert_eq!(
        set_env_attr(
            &library,
            std::ptr::null_mut(),
            SQL_ATTR_ODBC_VERSION,
            SQL_OV_ODBC3 as *mut c_void,
            0
        ),
        SQL_INVALID_HANDLE
    );
    assert_eq!(
        exec_direct(&library, std::ptr::null_mut(), "SELECT 1"),
        SQL_INVALID_HANDLE
    );
    assert_eq!(
        free_handle(&library, SQL_HANDLE_ENV, std::ptr::null_mut()),
        SQL_INVALID_HANDLE
    );
    assert_eq!(
        set_env_attr(
            &library,
            bogus,
            SQL_ATTR_ODBC_VERSION,
            SQL_OV_ODBC3 as *mut c_void,
            0
        ),
        SQL_INVALID_HANDLE
    );
    assert_eq!(exec_direct(&library, bogus, "SELECT 1"), SQL_INVALID_HANDLE);
    assert_eq!(
        free_handle(&library, SQL_HANDLE_ENV, bogus),
        SQL_INVALID_HANDLE
    );

    let fresh_dbc = alloc_dbc(&library, env);
    assert_eq!(
        free_handle(&library, SQL_HANDLE_DBC, fresh_dbc),
        SQL_SUCCESS
    );
    let fresh_stmt = alloc_stmt(&library, dbc);
    assert_eq!(
        free_handle(&library, SQL_HANDLE_STMT, fresh_stmt),
        SQL_SUCCESS
    );
    let before_freed = trace_lines(&trace_path).len();
    assert_eq!(
        set_env_attr(
            &library,
            fresh_dbc,
            SQL_ATTR_ODBC_VERSION,
            SQL_OV_ODBC3 as *mut c_void,
            0
        ),
        SQL_INVALID_HANDLE
    );
    assert_eq!(
        exec_direct(&library, fresh_stmt, "SELECT 1"),
        SQL_INVALID_HANDLE
    );
    assert_eq!(
        free_handle(&library, SQL_HANDLE_DBC, fresh_dbc),
        SQL_INVALID_HANDLE
    );
    assert_eq!(
        set_env_attr(
            &library,
            dbc,
            SQL_ATTR_ODBC_VERSION,
            SQL_OV_ODBC3 as *mut c_void,
            0
        ),
        SQL_INVALID_HANDLE
    );
    assert_eq!(exec_direct(&library, env, "SELECT 1"), SQL_INVALID_HANDLE);
    assert_eq!(
        trace_lines(&trace_path).len(),
        before_freed,
        "invalid handles are not traced"
    );
    assert!(before_freed > before);

    assert_eq!(free_handle(&library, SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    assert_eq!(disconnect(&library, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(&library, SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(&library, SQL_HANDLE_ENV, env), SQL_SUCCESS);
}

#[test]
fn trace_delegating_wrappers_emit_one_line_under_the_caller_name() {
    let fixture = DriverConfigFixture::with_sidecar(&mock());
    let trace_path = fixture.dir().join("trace.log");
    fixture.set("TraceFile", &trace_path.display().to_string());
    let library = library();

    let env = alloc_env(&library);
    assert_eq!(
        set_env_attr(
            &library,
            env,
            SQL_ATTR_ODBC_VERSION,
            SQL_OV_ODBC3 as *mut c_void,
            0
        ),
        SQL_SUCCESS
    );
    let dbc = alloc_dbc(&library, env);
    assert_eq!(connect_mock(&library, dbc), SQL_SUCCESS);
    let stmt = alloc_stmt(&library, dbc);

    let mut before = trace_lines(&trace_path).len();
    assert_eq!(cancel(&library, stmt), SQL_SUCCESS);
    let lines = trace_lines(&trace_path);
    assert_eq!(lines.len(), before + 1);
    assert_contains(&lines[before], " SQLCancel handle=stmt:");
    assert_not_contains(&lines[before], "SQLCancelHandle");
    before += 1;

    let (rc, env2) = alloc_env_fn(&library);
    assert_eq!(rc, SQL_SUCCESS);
    let lines = trace_lines(&trace_path);
    assert_eq!(lines.len(), before + 1);
    assert_contains(&lines[before], " SQLAllocEnv handle=none:null");
    assert_not_contains(&lines[before], "SQLAllocHandle");
    before += 1;

    assert_eq!(free_env_fn(&library, env2), SQL_SUCCESS);
    let lines = trace_lines(&trace_path);
    assert_eq!(lines.len(), before + 1);
    assert_contains(&lines[before], " SQLFreeEnv handle=env:");
    assert_not_contains(&lines[before], "SQLFreeHandle");
    before += 1;

    let (rc, dbc2) = alloc_connect_fn(&library, env);
    assert_eq!(rc, SQL_SUCCESS);
    let lines = trace_lines(&trace_path);
    assert_eq!(lines.len(), before + 1);
    assert_contains(&lines[before], " SQLAllocConnect handle=env:");
    assert_not_contains(&lines[before], "SQLAllocHandle");
    before += 1;

    assert_eq!(free_connect_fn(&library, dbc2), SQL_SUCCESS);
    let lines = trace_lines(&trace_path);
    assert_eq!(lines.len(), before + 1);
    assert_contains(&lines[before], " SQLFreeConnect handle=dbc:");
    assert_not_contains(&lines[before], "SQLFreeHandle");

    assert_eq!(free_handle(&library, SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    assert_eq!(disconnect(&library, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(&library, SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(&library, SQL_HANDLE_ENV, env), SQL_SUCCESS);
}

#[test]
fn trace_flex_odbc_trace_file_is_independent() {
    // Both channels enabled: the call trace and the host warning are separate.
    let fixture = DriverConfigFixture::with_sidecar(&mock());
    let trace_path = fixture.dir().join("trace.log");
    fixture.set("TraceFile", &trace_path.display().to_string());
    let env_guard = EnvGuard::new();
    let warn_path = fixture.dir().join("warn.log");
    env_guard.set("FLEX_ODBC_TRACE_FILE", warn_path.display().to_string());
    env_guard.set("MOCK_SIDECAR_MODE", "die-after-execute");
    let library = library();

    let env = alloc_env(&library);
    assert_eq!(
        set_env_attr(
            &library,
            env,
            SQL_ATTR_ODBC_VERSION,
            SQL_OV_ODBC3 as *mut c_void,
            0
        ),
        SQL_SUCCESS
    );
    let dbc = alloc_dbc(&library, env);
    assert_eq!(connect_mock(&library, dbc), SQL_SUCCESS);
    let stmt = alloc_stmt(&library, dbc);
    assert_eq!(
        prepare(
            &library,
            stmt,
            "select name from customers where customer_id = 1"
        ),
        SQL_SUCCESS
    );
    assert_eq!(execute(&library, stmt), SQL_SUCCESS);
    // The mock exits after the execute; freeing the statement's notice fails.
    assert_eq!(free_handle(&library, SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    let trace_text = read_trace(&trace_path);
    let warn_text = read_trace(&warn_path);
    assert_contains(&trace_text, " SQLFreeHandle handle=stmt:");
    assert_not_contains(&trace_text, "flex-odbc:");
    assert_contains(&warn_text, "flex-odbc:");
    assert_not_contains(&warn_text, " SQLFreeHandle ");
    // The dead sidecar's disconnect notice fails, so the host tears down
    // locally and reports the 01002 warning.
    assert_eq!(disconnect(&library, dbc), SQL_SUCCESS_WITH_INFO);
    assert_eq!(free_handle(&library, SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(&library, SQL_HANDLE_ENV, env), SQL_SUCCESS);
    drop(env_guard);
    drop(fixture);

    // Only FLEX_ODBC_TRACE_FILE: no call trace file is created.
    let fixture = DriverConfigFixture::with_sidecar(&mock());
    let env_guard = EnvGuard::new();
    let warn_path = fixture.dir().join("warn.log");
    env_guard.set("FLEX_ODBC_TRACE_FILE", warn_path.display().to_string());
    let library = common::library();
    let before = dir_entries(fixture.dir());
    let env = alloc_env(&library);
    assert_eq!(
        set_env_attr(
            &library,
            env,
            SQL_ATTR_ODBC_VERSION,
            SQL_OV_ODBC3 as *mut c_void,
            0
        ),
        SQL_SUCCESS
    );
    assert_eq!(free_handle(&library, SQL_HANDLE_ENV, env), SQL_SUCCESS);
    assert!(
        !warn_path.exists(),
        "no warning is written for a clean call"
    );
    assert_eq!(dir_entries(fixture.dir()), before);
    drop(env_guard);
    drop(fixture);

    // Only TraceFile: the warning channel is not written.
    let fixture = DriverConfigFixture::with_sidecar(&mock());
    let trace_path = fixture.dir().join("trace.log");
    fixture.set("TraceFile", &trace_path.display().to_string());
    let env_guard = EnvGuard::new();
    env_guard.set("MOCK_SIDECAR_MODE", "die-after-execute");
    let library = common::library();
    let env = alloc_env(&library);
    assert_eq!(
        set_env_attr(
            &library,
            env,
            SQL_ATTR_ODBC_VERSION,
            SQL_OV_ODBC3 as *mut c_void,
            0
        ),
        SQL_SUCCESS
    );
    let dbc = alloc_dbc(&library, env);
    assert_eq!(connect_mock(&library, dbc), SQL_SUCCESS);
    let stmt = alloc_stmt(&library, dbc);
    assert_eq!(
        prepare(
            &library,
            stmt,
            "select name from customers where customer_id = 1"
        ),
        SQL_SUCCESS
    );
    assert_eq!(execute(&library, stmt), SQL_SUCCESS);
    assert_eq!(free_handle(&library, SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    let trace_text = read_trace(&trace_path);
    assert_contains(&trace_text, " SQLFreeHandle handle=stmt:");
    assert_not_contains(&trace_text, "flex-odbc:");
    assert_eq!(disconnect(&library, dbc), SQL_SUCCESS_WITH_INFO);
    assert_eq!(free_handle(&library, SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(&library, SQL_HANDLE_ENV, env), SQL_SUCCESS);
}

#[test]
fn trace_does_not_read_or_write_sql_log() {
    let fixture = DriverConfigFixture::with_sidecar(&mock());
    let trace_path = fixture.dir().join("trace.log");
    fixture.set("TraceFile", &trace_path.display().to_string());
    let library = library();
    let cwd = tempfile::tempdir().expect("cwd");
    let _cwd = CwdGuard::enter(cwd.path());
    let dll_dir = dll_path().parent().expect("dll dir").to_path_buf();
    let dll_before = dir_entries(&dll_dir);

    let env = alloc_env(&library);
    assert_eq!(
        set_env_attr(
            &library,
            env,
            SQL_ATTR_ODBC_VERSION,
            SQL_OV_ODBC3 as *mut c_void,
            0
        ),
        SQL_SUCCESS
    );
    let dbc = alloc_dbc(&library, env);
    assert_eq!(connect_mock(&library, dbc), SQL_SUCCESS);
    let stmt = alloc_stmt(&library, dbc);
    assert_eq!(exec_direct(&library, stmt, "SELECT 1"), SQL_SUCCESS);
    assert_eq!(free_handle(&library, SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    assert_eq!(disconnect(&library, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(&library, SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(&library, SQL_HANDLE_ENV, env), SQL_SUCCESS);

    assert!(!cwd.path().join("SQL.LOG").exists(), "no SQL.LOG in CWD");
    assert!(!dll_dir.join("SQL.LOG").exists(), "no SQL.LOG in DLL dir");
    assert_eq!(dir_entries(&dll_dir), dll_before);
    let trace_text = read_trace(&trace_path);
    assert!(!trace_text.contains("[ODBC]"), "no DM trace markers");
    assert!(!trace_text.contains("SQL.LOG"), "no SQL.LOG reference");
}

#[test]
fn trace_concurrent_calls_write_complete_lines() {
    let fixture = DriverConfigFixture::with_sidecar(&mock());
    let trace_path = fixture.dir().join("trace.log");
    fixture.set("TraceFile", &trace_path.display().to_string());
    let library = library();
    let env = alloc_env(&library);
    assert_eq!(
        set_env_attr(
            &library,
            env,
            SQL_ATTR_ODBC_VERSION,
            SQL_OV_ODBC3 as *mut c_void,
            0
        ),
        SQL_SUCCESS
    );

    let threads = 8;
    let calls = 10;
    let mut handles = Vec::new();
    for _ in 0..threads {
        let env = env as usize;
        handles.push(std::thread::spawn(move || {
            let library = common::library();
            let env = env as SqlHandle;
            for _ in 0..calls {
                let mut value: usize = 0;
                let mut length: i32 = 0;
                let rc = get_env_attr(
                    &library,
                    env,
                    SQL_ATTR_ODBC_VERSION,
                    (&mut value as *mut usize).cast(),
                    0,
                    &mut length,
                );
                assert_eq!(rc, SQL_SUCCESS);
            }
        }));
    }
    for handle in handles {
        handle.join().expect("thread");
    }
    assert_eq!(free_handle(&library, SQL_HANDLE_ENV, env), SQL_SUCCESS);

    let lines = trace_lines(&trace_path);
    assert_eq!(
        lines.len(),
        2 + threads * calls + 1,
        "one line per call (alloc env, set env attr, gets, free env)"
    );
    for line in &lines {
        assert_line_format(line);
    }
    assert_complete_lines(&trace_path);
    drop(fixture);

    // With rotation, concurrent lines stay complete and bounded.
    let fixture = DriverConfigFixture::with_sidecar(&mock());
    let trace_path = fixture.dir().join("trace.log");
    fixture.set("TraceFile", &trace_path.display().to_string());
    fixture.set("TraceMaxBytes", "1024");
    let library = common::library();
    let env = alloc_env(&library);
    assert_eq!(
        set_env_attr(
            &library,
            env,
            SQL_ATTR_ODBC_VERSION,
            SQL_OV_ODBC3 as *mut c_void,
            0
        ),
        SQL_SUCCESS
    );
    let mut handles = Vec::new();
    for _ in 0..threads {
        let env = env as usize;
        handles.push(std::thread::spawn(move || {
            let library = common::library();
            let env = env as SqlHandle;
            for _ in 0..calls {
                let mut value: usize = 0;
                let mut length: i32 = 0;
                let rc = get_env_attr(
                    &library,
                    env,
                    SQL_ATTR_ODBC_VERSION,
                    (&mut value as *mut usize).cast(),
                    0,
                    &mut length,
                );
                assert_eq!(rc, SQL_SUCCESS);
            }
        }));
    }
    for handle in handles {
        handle.join().expect("thread");
    }
    assert_eq!(free_handle(&library, SQL_HANDLE_ENV, env), SQL_SUCCESS);
    flush_trace();

    let backup = PathBuf::from(format!("{}.1", trace_path.display()));
    assert!(trace_path.is_file());
    assert!(backup.is_file());
    let active = std::fs::metadata(&trace_path)
        .expect("active metadata")
        .len();
    let rotated = std::fs::metadata(&backup).expect("backup metadata").len();
    assert!(active <= 1024, "active file is capped: {active}");
    assert!(rotated <= 1024, "backup file is capped: {rotated}");
    assert!(active + rotated <= 2048, "total is bounded");
    assert!(!PathBuf::from(format!("{}.2", trace_path.display())).exists());
    assert_complete_lines(&trace_path);
    assert_complete_lines(&backup);
}

#[test]
fn trace_write_failure_does_not_change_return_code_or_post_diagnostic() {
    // TraceFile points at a directory, so every write fails.
    let fixture = DriverConfigFixture::with_sidecar(&mock());
    let trace_dir = fixture.dir().join("trace-dir");
    std::fs::create_dir(&trace_dir).expect("trace dir");
    fixture.set("TraceFile", &trace_dir.display().to_string());
    let library = library();

    let env = alloc_env(&library);
    assert_eq!(
        set_env_attr(
            &library,
            env,
            SQL_ATTR_ODBC_VERSION,
            SQL_OV_ODBC3 as *mut c_void,
            0
        ),
        SQL_SUCCESS
    );
    let dbc = alloc_dbc(&library, env);
    assert_eq!(connect_mock(&library, dbc), SQL_SUCCESS);
    let stmt = alloc_stmt(&library, dbc);
    assert_eq!(exec_direct(&library, stmt, "SELECT 1"), SQL_SUCCESS);
    assert_eq!(state_or_dash(&library, SQL_HANDLE_STMT, stmt), "-");
    assert_eq!(free_handle(&library, SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    assert_eq!(disconnect(&library, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(&library, SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(&library, SQL_HANDLE_ENV, env), SQL_SUCCESS);
    assert!(trace_dir.is_dir(), "the directory is untouched");
    assert_eq!(dir_entries(&trace_dir), Vec::<String>::new());
}

#[test]
fn trace_does_not_change_odbc_behavior() {
    fn run(trace: bool) -> Vec<(SqlReturn, String)> {
        let fixture = DriverConfigFixture::with_sidecar(&mock());
        if trace {
            let trace_path = fixture.dir().join("trace.log");
            fixture.set("TraceFile", &trace_path.display().to_string());
        }
        let library = library();
        let mut results = Vec::new();
        let env = alloc_env(&library);
        results.push((
            set_env_attr(
                &library,
                env,
                SQL_ATTR_ODBC_VERSION,
                SQL_OV_ODBC3 as *mut c_void,
                0,
            ),
            state_or_dash(&library, SQL_HANDLE_ENV, env),
        ));
        let dbc = alloc_dbc(&library, env);
        results.push((
            connect_mock(&library, dbc),
            state_or_dash(&library, SQL_HANDLE_DBC, dbc),
        ));
        let stmt = alloc_stmt(&library, dbc);
        results.push((
            exec_direct(&library, stmt, "SELECT 1"),
            state_or_dash(&library, SQL_HANDLE_STMT, stmt),
        ));
        results.push((
            fetch(&library, stmt),
            state_or_dash(&library, SQL_HANDLE_STMT, stmt),
        ));
        results.push((
            exec_direct(&library, stmt, "SELECT * FROM missing_table"),
            state_or_dash(&library, SQL_HANDLE_STMT, stmt),
        ));
        results.push((
            free_handle(&library, SQL_HANDLE_STMT, stmt),
            state_or_dash(&library, SQL_HANDLE_STMT, stmt),
        ));
        results.push((
            disconnect(&library, dbc),
            state_or_dash(&library, SQL_HANDLE_DBC, dbc),
        ));
        results.push((
            free_handle(&library, SQL_HANDLE_DBC, dbc),
            state_or_dash(&library, SQL_HANDLE_DBC, dbc),
        ));
        results.push((
            free_handle(&library, SQL_HANDLE_ENV, env),
            state_or_dash(&library, SQL_HANDLE_ENV, env),
        ));
        results
    }
    let off = run(false);
    let on = run(true);
    assert_eq!(on, off, "tracing is diagnostic-only");
}

#[derive(Default)]
struct Prepared {
    dbc: Option<SqlHandle>,
    stmt: Option<SqlHandle>,
    descs: Vec<SqlHandle>,
    call_handle: Option<SqlHandle>,
    connected_dbc: bool,
}

#[derive(Default)]
struct Cleanup {
    dbcs: Vec<SqlHandle>,
    stmts: Vec<SqlHandle>,
    descs: Vec<SqlHandle>,
    envs: Vec<SqlHandle>,
}

fn read_exported_symbols() -> Vec<String> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("exported-symbols.txt");
    let text = std::fs::read_to_string(&path).expect("read exported-symbols.txt");
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .filter_map(|line| line.split_whitespace().next())
        .map(str::to_owned)
        .collect()
}

fn prepare_symbol(
    library: &Library,
    symbol: &str,
    main_env: SqlHandle,
    main_dbc: SqlHandle,
) -> Prepared {
    let mut prepared = Prepared::default();
    match symbol {
        "SQLAllocHandle" | "SQLAllocConnect" | "SQLAllocEnv" => {}
        "SQLFreeHandle" | "SQLFreeConnect" => {
            prepared.call_handle = Some(alloc_dbc(library, main_env));
        }
        "SQLFreeEnv" => {
            prepared.call_handle = Some(alloc_env(library));
        }
        "SQLDisconnect" => {
            let dbc = alloc_dbc(library, main_env);
            let _ = connect_mock(library, dbc);
            prepared.dbc = Some(dbc);
        }
        "SQLConnect" | "SQLConnectW" | "SQLDriverConnect" | "SQLDriverConnectW" => {
            prepared.dbc = Some(alloc_dbc(library, main_env));
            prepared.connected_dbc = true;
        }
        "SQLCopyDesc" => {
            prepared.descs.push(alloc_desc(library, main_dbc));
            prepared.descs.push(alloc_desc(library, main_dbc));
        }
        "SQLGetDescField" | "SQLGetDescFieldW" | "SQLGetDescRec" | "SQLGetDescRecW"
        | "SQLSetDescField" | "SQLSetDescFieldW" | "SQLSetDescRec" => {
            prepared.descs.push(alloc_desc(library, main_dbc));
        }
        "SQLSetEnvAttr" | "SQLGetEnvAttr" | "SQLEndTran" | "SQLGetInfo" | "SQLGetInfoW"
        | "SQLGetFunctions" | "SQLNativeSql" | "SQLNativeSqlW" | "SQLSetConnectAttr"
        | "SQLSetConnectAttrW" | "SQLGetConnectAttr" | "SQLGetConnectAttrW" | "SQLCancel"
        | "SQLCancelHandle" | "SQLGetDiagRec" | "SQLGetDiagRecW" | "SQLGetDiagField"
        | "SQLGetDiagFieldW" | "SQLBrowseConnect" | "SQLBrowseConnectW" => {}
        _ => {
            prepared.stmt = Some(alloc_stmt(library, main_dbc));
        }
    }
    prepared
}

fn call_symbol(
    library: &Library,
    symbol: &str,
    main_env: SqlHandle,
    main_dbc: SqlHandle,
    main_stmt: SqlHandle,
    prepared: &Prepared,
) -> Cleanup {
    let mut cleanup = Cleanup::default();
    let dbc = prepared.dbc.unwrap_or(main_dbc);
    let stmt = prepared.stmt.unwrap_or(main_stmt);
    let env = main_env;
    match symbol {
        "SQLAllocHandle" => {
            let mut out: SqlHandle = std::ptr::null_mut();
            let _ = alloc_handle(library, SQL_HANDLE_DBC, main_env, &mut out);
            cleanup.dbcs.push(out);
        }
        "SQLFreeHandle" => {
            let _ = free_handle(
                library,
                SQL_HANDLE_DBC,
                prepared.call_handle.expect("call handle"),
            );
        }
        "SQLAllocEnv" => {
            let (_, out) = alloc_env_fn(library);
            cleanup.envs.push(out);
        }
        "SQLFreeEnv" => {
            let _ = free_env_fn(library, prepared.call_handle.expect("call handle"));
        }
        "SQLAllocConnect" => {
            let (_, out) = alloc_connect_fn(library, main_env);
            cleanup.dbcs.push(out);
        }
        "SQLFreeConnect" => {
            let _ = free_connect_fn(library, prepared.call_handle.expect("call handle"));
        }
        "SQLSetEnvAttr" => {
            let _ = set_env_attr(
                library,
                env,
                SQL_ATTR_OUTPUT_NTS,
                std::ptr::dangling_mut::<c_void>(),
                0,
            );
        }
        "SQLGetEnvAttr" => {
            let mut value: usize = 0;
            let mut length: i32 = 0;
            let _ = get_env_attr(
                library,
                env,
                SQL_ATTR_ODBC_VERSION,
                (&mut value as *mut usize).cast(),
                0,
                &mut length,
            );
        }
        "SQLConnect" => {
            let _ = connect_mock(library, dbc);
        }
        "SQLConnectW" => {
            let connect_w: Symbol<ConnectWFn> =
                unsafe { library.get(b"SQLConnectW\0") }.expect("SQLConnectW");
            let mut server = wide("mock");
            let mut user = wide("u");
            let mut password = wide("p");
            let _ = unsafe {
                connect_w(
                    dbc,
                    server.as_mut_ptr(),
                    SQL_NTS_LEN,
                    user.as_mut_ptr(),
                    SQL_NTS_LEN,
                    password.as_mut_ptr(),
                    SQL_NTS_LEN,
                )
            };
        }
        "SQLDriverConnect" => {
            let _ = driver_connect(library, dbc, "DSN=mock;");
        }
        "SQLDriverConnectW" => {
            let connect_w: Symbol<DriverConnectWFn> =
                unsafe { library.get(b"SQLDriverConnectW\0") }.expect("SQLDriverConnectW");
            let mut input = wide("DSN=mock;");
            let mut output = [0u16; 128];
            let mut output_length: i16 = 0;
            let _ = unsafe {
                connect_w(
                    dbc,
                    std::ptr::null_mut(),
                    input.as_mut_ptr(),
                    SQL_NTS_LEN,
                    output.as_mut_ptr(),
                    output.len() as i16,
                    &mut output_length,
                    SQL_DRIVER_NOPROMPT,
                )
            };
        }
        "SQLBrowseConnect" => {
            type BrowseConnectFn = unsafe extern "system" fn(
                SqlHandle,
                *mut u8,
                i16,
                *mut u8,
                i16,
                *mut i16,
            ) -> SqlReturn;
            let browse: Symbol<BrowseConnectFn> =
                unsafe { library.get(b"SQLBrowseConnect\0") }.expect("SQLBrowseConnect");
            let mut input = ansi("DSN=mock;");
            let mut output = [0u8; 128];
            let mut output_length: i16 = 0;
            let _ = unsafe {
                browse(
                    dbc,
                    input.as_mut_ptr(),
                    SQL_NTS_LEN,
                    output.as_mut_ptr(),
                    output.len() as i16,
                    &mut output_length,
                )
            };
        }
        "SQLBrowseConnectW" => {
            type BrowseConnectWFn = unsafe extern "system" fn(
                SqlHandle,
                *mut u16,
                i16,
                *mut u16,
                i16,
                *mut i16,
            ) -> SqlReturn;
            let browse_w: Symbol<BrowseConnectWFn> =
                unsafe { library.get(b"SQLBrowseConnectW\0") }.expect("SQLBrowseConnectW");
            let mut input = wide("DSN=mock;");
            let mut output = [0u16; 128];
            let mut output_length: i16 = 0;
            let _ = unsafe {
                browse_w(
                    dbc,
                    input.as_mut_ptr(),
                    SQL_NTS_LEN,
                    output.as_mut_ptr(),
                    output.len() as i16,
                    &mut output_length,
                )
            };
        }
        "SQLDisconnect" => {
            let _ = disconnect(library, dbc);
        }
        "SQLEndTran" => {
            let _ = end_tran(library, SQL_HANDLE_DBC, main_dbc, SQL_COMMIT);
        }
        "SQLPrepare" => {
            let _ = prepare(library, stmt, "SELECT 1");
        }
        "SQLPrepareW" => {
            let prepare_w: Symbol<PrepareWFn> =
                unsafe { library.get(b"SQLPrepareW\0") }.expect("SQLPrepareW");
            let mut text = wide("SELECT 1");
            let _ = unsafe { prepare_w(stmt, text.as_mut_ptr(), SQL_NTS_LEN as i32) };
        }
        "SQLExecDirect" => {
            let _ = exec_direct(library, stmt, "SELECT 1");
        }
        "SQLExecDirectW" => {
            let exec_w: Symbol<ExecDirectWFn> =
                unsafe { library.get(b"SQLExecDirectW\0") }.expect("SQLExecDirectW");
            let mut text = wide("SELECT 1");
            let _ = unsafe { exec_w(stmt, text.as_mut_ptr(), SQL_NTS_LEN as i32) };
        }
        "SQLExecute" => {
            let _ = execute(library, stmt);
        }
        "SQLParamData" => {
            let mut value: *mut c_void = std::ptr::null_mut();
            let _ = param_data(library, stmt, &mut value);
        }
        "SQLPutData" => {
            let mut data = [0u8; 4];
            let _ = put_data(library, stmt, data.as_mut_ptr().cast(), data.len() as isize);
        }
        "SQLMoreResults" => {
            let _ = more_results(library, stmt);
        }
        "SQLFreeStmt" => {
            let _ = free_stmt(library, stmt, SQL_CLOSE);
        }
        "SQLCloseCursor" => {
            let _ = close_cursor(library, stmt);
        }
        "SQLCopyDesc" => {
            let _ = copy_desc(library, prepared.descs[0], prepared.descs[1]);
        }
        "SQLSetCursorName" => {
            let _ = set_cursor_name(library, stmt, "C");
        }
        "SQLSetCursorNameW" => {
            let set_w: Symbol<SetCursorNameWFn> =
                unsafe { library.get(b"SQLSetCursorNameW\0") }.expect("SQLSetCursorNameW");
            let mut name = wide("C");
            let _ = unsafe { set_w(stmt, name.as_mut_ptr(), SQL_NTS_LEN) };
        }
        "SQLGetCursorName" => {
            let mut name = [0u8; 64];
            let mut name_length: i16 = 0;
            let _ = get_cursor_name(library, stmt, &mut name, &mut name_length);
        }
        "SQLGetCursorNameW" => {
            let get_w: Symbol<GetCursorNameWFn> =
                unsafe { library.get(b"SQLGetCursorNameW\0") }.expect("SQLGetCursorNameW");
            let mut name = [0u16; 64];
            let mut name_length: i16 = 0;
            let _ = unsafe { get_w(stmt, name.as_mut_ptr(), name.len() as i16, &mut name_length) };
        }
        "SQLNativeSql" => {
            let mut output = [0u8; 64];
            let mut output_length: i32 = 0;
            let _ = native_sql(
                library,
                main_dbc,
                "SELECT 1",
                &mut output,
                &mut output_length,
            );
        }
        "SQLNativeSqlW" => {
            let native_w: Symbol<NativeSqlWFn> =
                unsafe { library.get(b"SQLNativeSqlW\0") }.expect("SQLNativeSqlW");
            let mut input = wide("SELECT 1");
            let mut output = [0u16; 64];
            let mut output_length: i32 = 0;
            let _ = unsafe {
                native_w(
                    main_dbc,
                    input.as_mut_ptr(),
                    SQL_NTS_LEN as i32,
                    output.as_mut_ptr(),
                    output.len() as i32,
                    &mut output_length,
                )
            };
        }
        "SQLCancel" => {
            let _ = cancel(library, main_stmt);
        }
        "SQLCancelHandle" => {
            let _ = cancel_handle(library, SQL_HANDLE_STMT, main_stmt);
        }
        "SQLFetch" => {
            let _ = fetch(library, stmt);
        }
        "SQLFetchScroll" => {
            let _ = fetch_scroll(library, stmt, SQL_FETCH_NEXT, 0);
        }
        "SQLExtendedFetch" => {
            let mut row_count: usize = 0;
            let mut row_status: u16 = 0;
            let _ = extended_fetch(
                library,
                stmt,
                SQL_FETCH_NEXT as u16,
                0,
                &mut row_count,
                &mut row_status,
            );
        }
        "SQLBindCol" => {
            let mut buf = [0u8; 16];
            let mut indicator: isize = 0;
            let _ = bind_col(
                library,
                stmt,
                1,
                SQL_C_CHAR,
                buf.as_mut_ptr().cast(),
                buf.len() as isize,
                &mut indicator,
            );
        }
        "SQLBindParameter" => {
            let mut value = [0u8; 16];
            let mut indicator: isize = 0;
            let _ = bind_parameter(
                library,
                stmt,
                1,
                SQL_PARAM_INPUT,
                SQL_C_CHAR,
                SQL_VARCHAR,
                10,
                0,
                value.as_mut_ptr().cast(),
                value.len() as isize,
                &mut indicator,
            );
        }
        "SQLGetData" => {
            let mut buf = [0u8; 16];
            let mut indicator: isize = 0;
            let _ = get_data(
                library,
                stmt,
                1,
                SQL_C_CHAR,
                buf.as_mut_ptr().cast(),
                buf.len() as isize,
                &mut indicator,
            );
        }
        "SQLGetDescField" => {
            let mut value: i16 = 0;
            let mut length: i32 = 0;
            let _ = get_desc_field(
                library,
                prepared.descs[0],
                0,
                SQL_DESC_COUNT,
                (&mut value as *mut i16).cast(),
                0,
                &mut length,
            );
        }
        "SQLGetDescFieldW" => {
            let get_w: Symbol<GetDescFieldWFn> =
                unsafe { library.get(b"SQLGetDescFieldW\0") }.expect("SQLGetDescFieldW");
            let mut value: i16 = 0;
            let mut length: i32 = 0;
            let _ = unsafe {
                get_w(
                    prepared.descs[0],
                    0,
                    SQL_DESC_COUNT,
                    (&mut value as *mut i16).cast(),
                    0,
                    &mut length,
                )
            };
        }
        "SQLGetDescRec" => {
            let mut name = [0u8; 64];
            let mut name_length: i16 = 0;
            let mut type_code: i16 = 0;
            let mut sub_type: i16 = 0;
            let mut length: isize = 0;
            let mut precision: i16 = 0;
            let mut scale: i16 = 0;
            let mut nullable: i16 = 0;
            let _ = get_desc_rec(
                library,
                prepared.descs[0],
                1,
                name.as_mut_ptr(),
                name.len() as i16,
                &mut name_length,
                &mut type_code,
                &mut sub_type,
                &mut length,
                &mut precision,
                &mut scale,
                &mut nullable,
            );
        }
        "SQLGetDescRecW" => {
            let get_w: Symbol<GetDescRecWFn> =
                unsafe { library.get(b"SQLGetDescRecW\0") }.expect("SQLGetDescRecW");
            let mut name = [0u16; 64];
            let mut name_length: i16 = 0;
            let mut type_code: i16 = 0;
            let mut sub_type: i16 = 0;
            let mut length: isize = 0;
            let mut precision: i16 = 0;
            let mut scale: i16 = 0;
            let mut nullable: i16 = 0;
            let _ = unsafe {
                get_w(
                    prepared.descs[0],
                    1,
                    name.as_mut_ptr(),
                    name.len() as i16,
                    &mut name_length,
                    &mut type_code,
                    &mut sub_type,
                    &mut length,
                    &mut precision,
                    &mut scale,
                    &mut nullable,
                )
            };
        }
        "SQLSetDescField" => {
            let _ = set_desc_field(
                library,
                prepared.descs[0],
                0,
                SQL_DESC_COUNT,
                descriptor_integer(1),
                0,
            );
        }
        "SQLSetDescFieldW" => {
            let set_w: Symbol<SetDescFieldWFn> =
                unsafe { library.get(b"SQLSetDescFieldW\0") }.expect("SQLSetDescFieldW");
            let _ = unsafe {
                set_w(
                    prepared.descs[0],
                    0,
                    SQL_DESC_COUNT,
                    descriptor_integer(1),
                    0,
                )
            };
        }
        "SQLSetDescRec" => {
            let _ = set_desc_rec(
                library,
                prepared.descs[0],
                1,
                SQL_C_CHAR,
                0,
                10,
                0,
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            );
        }
        "SQLNumParams" => {
            let mut count: i16 = 0;
            let _ = num_params(library, stmt, &mut count);
        }
        "SQLDescribeParam" => {
            let mut data_type: i16 = 0;
            let mut column_size: usize = 0;
            let mut decimal_digits: i16 = 0;
            let mut nullable: i16 = 0;
            let _ = describe_param(
                library,
                stmt,
                1,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            );
        }
        "SQLNumResultCols" => {
            let mut count: i16 = 0;
            let _ = num_result_cols(library, stmt, &mut count);
        }
        "SQLDescribeCol" => {
            let mut name = [0u8; 64];
            let mut name_length: i16 = 0;
            let mut data_type: i16 = 0;
            let mut column_size: usize = 0;
            let mut decimal_digits: i16 = 0;
            let mut nullable: i16 = 0;
            let _ = describe_col(
                library,
                stmt,
                1,
                name.as_mut_ptr(),
                name.len() as i16,
                &mut name_length,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            );
        }
        "SQLDescribeColW" => {
            let describe_w: Symbol<DescribeColWFn> =
                unsafe { library.get(b"SQLDescribeColW\0") }.expect("SQLDescribeColW");
            let mut name = [0u16; 64];
            let mut name_length: i16 = 0;
            let mut data_type: i16 = 0;
            let mut column_size: usize = 0;
            let mut decimal_digits: i16 = 0;
            let mut nullable: i16 = 0;
            let _ = unsafe {
                describe_w(
                    stmt,
                    1,
                    name.as_mut_ptr(),
                    name.len() as i16,
                    &mut name_length,
                    &mut data_type,
                    &mut column_size,
                    &mut decimal_digits,
                    &mut nullable,
                )
            };
        }
        "SQLColAttribute" => {
            let mut buf = [0u8; 64];
            let mut string_length: i16 = 0;
            let mut numeric: isize = 0;
            let _ = col_attribute(
                library,
                stmt,
                1,
                SQL_DESC_NAME,
                buf.as_mut_ptr().cast(),
                buf.len() as i16,
                &mut string_length,
                &mut numeric,
            );
        }
        "SQLColAttributeW" => {
            let attribute_w: Symbol<ColAttributeFn> =
                unsafe { library.get(b"SQLColAttributeW\0") }.expect("SQLColAttributeW");
            let mut buf = [0u16; 64];
            let mut string_length: i16 = 0;
            let mut numeric: isize = 0;
            let _ = unsafe {
                attribute_w(
                    stmt,
                    1,
                    SQL_DESC_NAME,
                    buf.as_mut_ptr().cast(),
                    (buf.len() * 2) as i16,
                    &mut string_length,
                    &mut numeric,
                )
            };
        }
        "SQLRowCount" => {
            let mut count: isize = 0;
            let _ = row_count(library, stmt, &mut count);
        }
        "SQLGetInfo" => {
            let mut buf = [0u8; 64];
            let mut length: i16 = 0;
            let _ = get_info(
                library,
                main_dbc,
                SQL_DRIVER_NAME,
                buf.as_mut_ptr().cast(),
                buf.len() as i16,
                &mut length,
            );
        }
        "SQLGetInfoW" => {
            let get_w: Symbol<GetInfoFn> =
                unsafe { library.get(b"SQLGetInfoW\0") }.expect("SQLGetInfoW");
            let mut buf = [0u16; 64];
            let mut length: i16 = 0;
            let _ = unsafe {
                get_w(
                    main_dbc,
                    SQL_DRIVER_NAME,
                    buf.as_mut_ptr().cast(),
                    (buf.len() * 2) as i16,
                    &mut length,
                )
            };
        }
        "SQLGetFunctions" => {
            let mut supported: u16 = 0;
            let _ = get_functions(library, main_dbc, SQL_API_SQLFETCH, &mut supported);
        }
        "SQLGetTypeInfo" => {
            let _ = get_type_info(library, stmt, 0);
        }
        "SQLGetTypeInfoW" => {
            let get_w: Symbol<GetTypeInfoWFn> =
                unsafe { library.get(b"SQLGetTypeInfoW\0") }.expect("SQLGetTypeInfoW");
            let _ = unsafe { get_w(stmt, 0) };
        }
        "SQLTables" => {
            let _ = tables(
                library,
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            );
        }
        "SQLTablesW" => {
            let call_w: Symbol<TablesWFn> =
                unsafe { library.get(b"SQLTablesW\0") }.expect("SQLTablesW");
            let _ = unsafe {
                call_w(
                    stmt,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    0,
                )
            };
        }
        "SQLColumns" => {
            let _ = columns(
                library,
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            );
        }
        "SQLColumnsW" => {
            let call_w: Symbol<ColumnsWFn> =
                unsafe { library.get(b"SQLColumnsW\0") }.expect("SQLColumnsW");
            let _ = unsafe {
                call_w(
                    stmt,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    0,
                )
            };
        }
        "SQLColumnPrivileges" => {
            let _ = column_privileges(
                library,
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            );
        }
        "SQLColumnPrivilegesW" => {
            let call_w: Symbol<ColumnPrivilegesWFn> =
                unsafe { library.get(b"SQLColumnPrivilegesW\0") }.expect("SQLColumnPrivilegesW");
            let _ = unsafe {
                call_w(
                    stmt,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    0,
                )
            };
        }
        "SQLPrimaryKeys" => {
            let _ = primary_keys(
                library,
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            );
        }
        "SQLPrimaryKeysW" => {
            let call_w: Symbol<PrimaryKeysWFn> =
                unsafe { library.get(b"SQLPrimaryKeysW\0") }.expect("SQLPrimaryKeysW");
            let _ = unsafe {
                call_w(
                    stmt,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    0,
                )
            };
        }
        "SQLForeignKeys" => {
            let _ = foreign_keys(
                library,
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
            );
        }
        "SQLForeignKeysW" => {
            let call_w: Symbol<ForeignKeysWFn> =
                unsafe { library.get(b"SQLForeignKeysW\0") }.expect("SQLForeignKeysW");
            let _ = unsafe {
                call_w(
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
                )
            };
        }
        "SQLSpecialColumns" => {
            let _ = special_columns(
                library,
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
            );
        }
        "SQLSpecialColumnsW" => {
            let call_w: Symbol<SpecialColumnsWFn> =
                unsafe { library.get(b"SQLSpecialColumnsW\0") }.expect("SQLSpecialColumnsW");
            let _ = unsafe {
                call_w(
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
                )
            };
        }
        "SQLStatistics" => {
            let _ = statistics(
                library,
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                SQL_INDEX_UNIQUE,
                SQL_QUICK,
            );
        }
        "SQLStatisticsW" => {
            let call_w: Symbol<StatisticsWFn> =
                unsafe { library.get(b"SQLStatisticsW\0") }.expect("SQLStatisticsW");
            let _ = unsafe {
                call_w(
                    stmt,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    0,
                    SQL_INDEX_UNIQUE,
                    SQL_QUICK,
                )
            };
        }
        "SQLProcedureColumns" => {
            let _ = procedure_columns(
                library,
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            );
        }
        "SQLProcedureColumnsW" => {
            let call_w: Symbol<ProcedureColumnsWFn> =
                unsafe { library.get(b"SQLProcedureColumnsW\0") }.expect("SQLProcedureColumnsW");
            let _ = unsafe {
                call_w(
                    stmt,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    0,
                )
            };
        }
        "SQLProcedures" => {
            let _ = procedures(
                library,
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            );
        }
        "SQLProceduresW" => {
            let call_w: Symbol<ProceduresWFn> =
                unsafe { library.get(b"SQLProceduresW\0") }.expect("SQLProceduresW");
            let _ = unsafe {
                call_w(
                    stmt,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    0,
                )
            };
        }
        "SQLTablePrivileges" => {
            let _ = table_privileges(
                library,
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            );
        }
        "SQLTablePrivilegesW" => {
            let call_w: Symbol<TablePrivilegesWFn> =
                unsafe { library.get(b"SQLTablePrivilegesW\0") }.expect("SQLTablePrivilegesW");
            let _ = unsafe {
                call_w(
                    stmt,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    0,
                )
            };
        }
        "SQLGetDiagRec" => {
            let mut state = [0u8; 6];
            let mut native: i32 = 0;
            let mut message = [0u8; 64];
            let mut text_length: i16 = 0;
            let _ = get_diag_rec(
                library,
                SQL_HANDLE_STMT,
                main_stmt,
                1,
                state.as_mut_ptr(),
                &mut native,
                message.as_mut_ptr(),
                message.len() as i16,
                &mut text_length,
            );
        }
        "SQLGetDiagRecW" => {
            let get_w: Symbol<GetDiagRecWFn> =
                unsafe { library.get(b"SQLGetDiagRecW\0") }.expect("SQLGetDiagRecW");
            let mut state = [0u16; 6];
            let mut native: i32 = 0;
            let mut message = [0u16; 64];
            let mut text_length: i16 = 0;
            let _ = unsafe {
                get_w(
                    SQL_HANDLE_STMT,
                    main_stmt,
                    1,
                    state.as_mut_ptr(),
                    &mut native,
                    message.as_mut_ptr(),
                    message.len() as i16,
                    &mut text_length,
                )
            };
        }
        "SQLGetDiagField" => {
            let mut count: i32 = 0;
            let mut length: i16 = 0;
            let _ = get_diag_field(
                library,
                SQL_HANDLE_STMT,
                main_stmt,
                0,
                SQL_DIAG_NUMBER,
                (&mut count as *mut i32).cast(),
                0,
                &mut length,
            );
        }
        "SQLGetDiagFieldW" => {
            let get_w: Symbol<GetDiagFieldFn> =
                unsafe { library.get(b"SQLGetDiagFieldW\0") }.expect("SQLGetDiagFieldW");
            let mut count: i32 = 0;
            let mut length: i16 = 0;
            let _ = unsafe {
                get_w(
                    SQL_HANDLE_STMT,
                    main_stmt,
                    0,
                    SQL_DIAG_NUMBER,
                    (&mut count as *mut i32).cast(),
                    0,
                    &mut length,
                )
            };
        }
        "SQLSetStmtAttr" => {
            let _ = set_stmt_attr(library, stmt, SQL_ATTR_MAX_ROWS, 10usize as *mut c_void, 0);
        }
        "SQLSetStmtAttrW" => {
            let set_w: Symbol<SetAttrFn> =
                unsafe { library.get(b"SQLSetStmtAttrW\0") }.expect("SQLSetStmtAttrW");
            let _ = unsafe { set_w(stmt, SQL_ATTR_MAX_ROWS, 10usize as *mut c_void, 0) };
        }
        "SQLGetStmtAttr" => {
            let mut value: usize = 0;
            let mut length: i32 = 0;
            let _ = get_stmt_attr(
                library,
                stmt,
                SQL_ATTR_MAX_ROWS,
                (&mut value as *mut usize).cast(),
                0,
                &mut length,
            );
        }
        "SQLGetStmtAttrW" => {
            let get_w: Symbol<GetAttrFn> =
                unsafe { library.get(b"SQLGetStmtAttrW\0") }.expect("SQLGetStmtAttrW");
            let mut value: usize = 0;
            let mut length: i32 = 0;
            let _ = unsafe {
                get_w(
                    stmt,
                    SQL_ATTR_MAX_ROWS,
                    (&mut value as *mut usize).cast(),
                    0,
                    &mut length,
                )
            };
        }
        "SQLSetConnectAttr" => {
            let _ = set_connect_attr(
                library,
                main_dbc,
                SQL_ATTR_LOGIN_TIMEOUT,
                5usize as *mut c_void,
                0,
            );
        }
        "SQLSetConnectAttrW" => {
            let set_w: Symbol<SetAttrFn> =
                unsafe { library.get(b"SQLSetConnectAttrW\0") }.expect("SQLSetConnectAttrW");
            let _ = unsafe { set_w(main_dbc, SQL_ATTR_LOGIN_TIMEOUT, 5usize as *mut c_void, 0) };
        }
        "SQLGetConnectAttr" => {
            let mut value: usize = 0;
            let mut length: i32 = 0;
            let _ = get_connect_attr(
                library,
                main_dbc,
                SQL_ATTR_CONNECTION_DEAD,
                (&mut value as *mut usize).cast(),
                0,
                &mut length,
            );
        }
        "SQLGetConnectAttrW" => {
            let get_w: Symbol<GetAttrFn> =
                unsafe { library.get(b"SQLGetConnectAttrW\0") }.expect("SQLGetConnectAttrW");
            let mut value: usize = 0;
            let mut length: i32 = 0;
            let _ = unsafe {
                get_w(
                    main_dbc,
                    SQL_ATTR_CONNECTION_DEAD,
                    (&mut value as *mut usize).cast(),
                    0,
                    &mut length,
                )
            };
        }
        "SQLSetPos" => {
            let _ = set_pos(library, stmt, 1, SQL_POSITION, SQL_LOCK_NO_CHANGE);
        }
        "SQLBulkOperations" => {
            let _ = bulk_operations(library, stmt, SQL_ADD);
        }
        "SQLCompleteAsync" => {
            let complete: Symbol<CompleteAsyncFn> =
                unsafe { library.get(b"SQLCompleteAsync\0") }.expect("SQLCompleteAsync");
            let mut async_code: i16 = 0;
            let _ = unsafe { complete(SQL_HANDLE_STMT, stmt, &mut async_code) };
        }
        other => panic!("unhandled exported symbol: {other}"),
    }
    cleanup
}

fn cleanup_symbol(library: &Library, prepared: &Prepared, cleanup: &Cleanup) {
    if prepared.connected_dbc
        && let Some(dbc) = prepared.dbc
    {
        let _ = disconnect(library, dbc);
    }
    for &dbc in prepared.dbc.iter().chain(cleanup.dbcs.iter()) {
        let _ = free_handle(library, SQL_HANDLE_DBC, dbc);
    }
    for &stmt in prepared.stmt.iter().chain(cleanup.stmts.iter()) {
        let _ = free_handle(library, SQL_HANDLE_STMT, stmt);
    }
    for &desc in prepared.descs.iter().chain(cleanup.descs.iter()) {
        let _ = free_handle(library, SQL_HANDLE_DESC, desc);
    }
    for &env in cleanup.envs.iter() {
        let _ = free_handle(library, SQL_HANDLE_ENV, env);
    }
}

#[test]
fn trace_every_exported_entrypoint_writes_one_line_under_its_own_name() {
    let fixture = DriverConfigFixture::with_sidecar(&mock());
    let trace_path = fixture.dir().join("trace.log");
    fixture.set("TraceFile", &trace_path.display().to_string());
    let library = library();
    let symbols = read_exported_symbols();
    assert_eq!(symbols.len(), 96, "exported symbol count");

    let main_env = alloc_env(&library);
    assert_eq!(
        set_env_attr(
            &library,
            main_env,
            SQL_ATTR_ODBC_VERSION,
            SQL_OV_ODBC3 as *mut c_void,
            0
        ),
        SQL_SUCCESS
    );
    let main_dbc = alloc_dbc(&library, main_env);
    assert_eq!(connect_mock(&library, main_dbc), SQL_SUCCESS);
    let main_stmt = alloc_stmt(&library, main_dbc);

    for symbol in &symbols {
        let prepared = prepare_symbol(&library, symbol, main_env, main_dbc);
        let before = trace_lines(&trace_path).len();
        let cleanup = call_symbol(&library, symbol, main_env, main_dbc, main_stmt, &prepared);
        let lines = trace_lines(&trace_path);
        assert_eq!(
            lines.len(),
            before + 1,
            "{symbol} must write exactly one line"
        );
        let line = &lines[before];
        assert!(
            line.contains(&format!(" {symbol} handle=")),
            "{symbol} must be logged under its own name"
        );
        assert_line_format(line);
        cleanup_symbol(&library, &prepared, &cleanup);
    }

    assert_eq!(
        free_handle(&library, SQL_HANDLE_STMT, main_stmt),
        SQL_SUCCESS
    );
    assert_eq!(disconnect(&library, main_dbc), SQL_SUCCESS);
    assert_eq!(free_handle(&library, SQL_HANDLE_DBC, main_dbc), SQL_SUCCESS);
    assert_eq!(free_handle(&library, SQL_HANDLE_ENV, main_env), SQL_SUCCESS);
}
