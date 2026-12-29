use crate::*;
use libloading::Library;
use std::path::{Path, PathBuf};

type AllocHandleFn = unsafe extern "system" fn(SQLSMALLINT, SQLHANDLE, *mut SQLHANDLE) -> SQLRETURN;
type FreeHandleFn = unsafe extern "system" fn(SQLSMALLINT, SQLHANDLE) -> SQLRETURN;
type CancelHandleFn = unsafe extern "system" fn(SQLSMALLINT, SQLHANDLE) -> SQLRETURN;
type CancelFn = unsafe extern "system" fn(SQLHANDLE) -> SQLRETURN;
type CompleteAsyncFn =
    unsafe extern "system" fn(SQLSMALLINT, SQLHANDLE, *mut SQLRETURN) -> SQLRETURN;
type SetEnvAttrFn =
    unsafe extern "system" fn(SQLHENV, SQLINTEGER, SQLPOINTER, SQLINTEGER) -> SQLRETURN;
type SetConnectAttrFn =
    unsafe extern "system" fn(SQLHDBC, SQLINTEGER, SQLPOINTER, SQLINTEGER) -> SQLRETURN;
type DriverConnectFn = unsafe extern "system" fn(
    SQLHDBC,
    SQLHWND,
    *mut SQLCHAR,
    SQLSMALLINT,
    *mut SQLCHAR,
    SQLSMALLINT,
    *mut SQLSMALLINT,
    SQLUSMALLINT,
) -> SQLRETURN;
type SqlConnectFn = unsafe extern "system" fn(
    SQLHDBC,
    *mut SQLCHAR,
    SQLSMALLINT,
    *mut SQLCHAR,
    SQLSMALLINT,
    *mut SQLCHAR,
    SQLSMALLINT,
) -> SQLRETURN;
type DisconnectFn = unsafe extern "system" fn(SQLHDBC) -> SQLRETURN;
type ExecDirectFn = unsafe extern "system" fn(SQLHSTMT, *mut SQLCHAR, SQLINTEGER) -> SQLRETURN;
type ExecDirectWFn = unsafe extern "system" fn(SQLHSTMT, *mut SQLWCHAR, SQLINTEGER) -> SQLRETURN;
type ExecuteFn = unsafe extern "system" fn(SQLHSTMT) -> SQLRETURN;
type MoreResultsFn = unsafe extern "system" fn(SQLHSTMT) -> SQLRETURN;
type ParamDataFn = unsafe extern "system" fn(SQLHSTMT, *mut SQLPOINTER) -> SQLRETURN;
type PutDataFn = unsafe extern "system" fn(SQLHSTMT, SQLPOINTER, SQLLEN) -> SQLRETURN;
type FetchFn = unsafe extern "system" fn(SQLHSTMT) -> SQLRETURN;
type FetchScrollFn = unsafe extern "system" fn(SQLHSTMT, SQLSMALLINT, SQLLEN) -> SQLRETURN;
type ExtendedFetchFn = unsafe extern "system" fn(
    SQLHSTMT,
    SQLUSMALLINT,
    SQLLEN,
    *mut SQLULEN,
    *mut SQLUSMALLINT,
) -> SQLRETURN;
type BindColFn = unsafe extern "system" fn(
    SQLHSTMT,
    SQLUSMALLINT,
    SQLSMALLINT,
    SQLPOINTER,
    SQLLEN,
    *mut SQLLEN,
) -> SQLRETURN;
type NumResultColsFn = unsafe extern "system" fn(SQLHSTMT, *mut SQLSMALLINT) -> SQLRETURN;
type NumParamsFn = unsafe extern "system" fn(SQLHSTMT, *mut SQLSMALLINT) -> SQLRETURN;
type DescribeColFn = unsafe extern "system" fn(
    SQLHSTMT,
    SQLUSMALLINT,
    *mut SQLCHAR,
    SQLSMALLINT,
    *mut SQLSMALLINT,
    *mut SQLSMALLINT,
    *mut SQLULEN,
    *mut SQLSMALLINT,
    *mut SQLSMALLINT,
) -> SQLRETURN;
type ColAttributeFn = unsafe extern "system" fn(
    SQLHSTMT,
    SQLUSMALLINT,
    SQLUSMALLINT,
    SQLPOINTER,
    SQLSMALLINT,
    *mut SQLSMALLINT,
    *mut SQLLEN,
) -> SQLRETURN;
type RowCountFn = unsafe extern "system" fn(SQLHSTMT, *mut SQLLEN) -> SQLRETURN;
type GetTypeInfoFn = unsafe extern "system" fn(SQLHSTMT, SQLSMALLINT) -> SQLRETURN;
type TablesFn = unsafe extern "system" fn(
    SQLHSTMT,
    *mut SQLCHAR,
    SQLSMALLINT,
    *mut SQLCHAR,
    SQLSMALLINT,
    *mut SQLCHAR,
    SQLSMALLINT,
    *mut SQLCHAR,
    SQLSMALLINT,
) -> SQLRETURN;
type ColumnsFn = unsafe extern "system" fn(
    SQLHSTMT,
    *mut SQLCHAR,
    SQLSMALLINT,
    *mut SQLCHAR,
    SQLSMALLINT,
    *mut SQLCHAR,
    SQLSMALLINT,
    *mut SQLCHAR,
    SQLSMALLINT,
) -> SQLRETURN;
type PrimaryKeysFn = unsafe extern "system" fn(
    SQLHSTMT,
    *mut SQLCHAR,
    SQLSMALLINT,
    *mut SQLCHAR,
    SQLSMALLINT,
    *mut SQLCHAR,
    SQLSMALLINT,
) -> SQLRETURN;
type StatisticsFn = unsafe extern "system" fn(
    SQLHSTMT,
    *mut SQLCHAR,
    SQLSMALLINT,
    *mut SQLCHAR,
    SQLSMALLINT,
    *mut SQLCHAR,
    SQLSMALLINT,
    SQLUSMALLINT,
    SQLUSMALLINT,
) -> SQLRETURN;
type SpecialColumnsFn = unsafe extern "system" fn(
    SQLHSTMT,
    SQLSMALLINT,
    *mut SQLCHAR,
    SQLSMALLINT,
    *mut SQLCHAR,
    SQLSMALLINT,
    *mut SQLCHAR,
    SQLSMALLINT,
    SQLSMALLINT,
    SQLSMALLINT,
) -> SQLRETURN;
type ProceduresFn = unsafe extern "system" fn(
    SQLHSTMT,
    *mut SQLCHAR,
    SQLSMALLINT,
    *mut SQLCHAR,
    SQLSMALLINT,
    *mut SQLCHAR,
    SQLSMALLINT,
) -> SQLRETURN;
type TablePrivilegesFn = unsafe extern "system" fn(
    SQLHSTMT,
    *mut SQLCHAR,
    SQLSMALLINT,
    *mut SQLCHAR,
    SQLSMALLINT,
    *mut SQLCHAR,
    SQLSMALLINT,
) -> SQLRETURN;
type ColumnPrivilegesFn = unsafe extern "system" fn(
    SQLHSTMT,
    *mut SQLCHAR,
    SQLSMALLINT,
    *mut SQLCHAR,
    SQLSMALLINT,
    *mut SQLCHAR,
    SQLSMALLINT,
    *mut SQLCHAR,
    SQLSMALLINT,
) -> SQLRETURN;
type ProcedureColumnsFn = unsafe extern "system" fn(
    SQLHSTMT,
    *mut SQLCHAR,
    SQLSMALLINT,
    *mut SQLCHAR,
    SQLSMALLINT,
    *mut SQLCHAR,
    SQLSMALLINT,
    *mut SQLCHAR,
    SQLSMALLINT,
) -> SQLRETURN;
type ForeignKeysFn = unsafe extern "system" fn(
    SQLHSTMT,
    *mut SQLCHAR,
    SQLSMALLINT,
    *mut SQLCHAR,
    SQLSMALLINT,
    *mut SQLCHAR,
    SQLSMALLINT,
    *mut SQLCHAR,
    SQLSMALLINT,
    *mut SQLCHAR,
    SQLSMALLINT,
    *mut SQLCHAR,
    SQLSMALLINT,
) -> SQLRETURN;
type GetInfoFn = unsafe extern "system" fn(
    SQLHDBC,
    SQLUSMALLINT,
    SQLPOINTER,
    SQLSMALLINT,
    *mut SQLSMALLINT,
) -> SQLRETURN;
type GetFunctionsFn =
    unsafe extern "system" fn(SQLHDBC, SQLUSMALLINT, *mut SQLUSMALLINT) -> SQLRETURN;
type DescribeParamFn = unsafe extern "system" fn(
    SQLHSTMT,
    SQLUSMALLINT,
    *mut SQLSMALLINT,
    *mut SQLULEN,
    *mut SQLSMALLINT,
    *mut SQLSMALLINT,
) -> SQLRETURN;
type GetDataFn = unsafe extern "system" fn(
    SQLHSTMT,
    SQLUSMALLINT,
    SQLSMALLINT,
    SQLPOINTER,
    SQLLEN,
    *mut SQLLEN,
) -> SQLRETURN;
type FreeStmtFn = unsafe extern "system" fn(SQLHSTMT, SQLUSMALLINT) -> SQLRETURN;
type CloseCursorFn = unsafe extern "system" fn(SQLHSTMT) -> SQLRETURN;
type SetCursorNameFn = unsafe extern "system" fn(SQLHSTMT, *mut SQLCHAR, SQLSMALLINT) -> SQLRETURN;
type SetCursorNameWFn =
    unsafe extern "system" fn(SQLHSTMT, *mut SQLWCHAR, SQLSMALLINT) -> SQLRETURN;
type GetCursorNameFn =
    unsafe extern "system" fn(SQLHSTMT, *mut SQLCHAR, SQLSMALLINT, *mut SQLSMALLINT) -> SQLRETURN;
type GetCursorNameWFn =
    unsafe extern "system" fn(SQLHSTMT, *mut SQLWCHAR, SQLSMALLINT, *mut SQLSMALLINT) -> SQLRETURN;
type NativeSqlFn = unsafe extern "system" fn(
    SQLHDBC,
    *mut SQLCHAR,
    SQLINTEGER,
    *mut SQLCHAR,
    SQLINTEGER,
    *mut SQLINTEGER,
) -> SQLRETURN;
type NativeSqlWFn = unsafe extern "system" fn(
    SQLHDBC,
    *mut SQLWCHAR,
    SQLINTEGER,
    *mut SQLWCHAR,
    SQLINTEGER,
    *mut SQLINTEGER,
) -> SQLRETURN;
type BindParameterFn = unsafe extern "system" fn(
    SQLHSTMT,
    SQLUSMALLINT,
    SQLSMALLINT,
    SQLSMALLINT,
    SQLSMALLINT,
    SQLULEN,
    SQLSMALLINT,
    SQLPOINTER,
    SQLLEN,
    *mut SQLLEN,
) -> SQLRETURN;
type StmtAttrFn = unsafe extern "system" fn(
    SQLHSTMT,
    SQLINTEGER,
    SQLPOINTER,
    SQLINTEGER,
    *mut SQLINTEGER,
) -> SQLRETURN;
type GetDescFieldFn = unsafe extern "system" fn(
    SQLHDESC,
    SQLSMALLINT,
    SQLSMALLINT,
    SQLPOINTER,
    SQLINTEGER,
    *mut SQLINTEGER,
) -> SQLRETURN;
type GetDescFieldWFn = unsafe extern "system" fn(
    SQLHDESC,
    SQLSMALLINT,
    SQLSMALLINT,
    SQLPOINTER,
    SQLINTEGER,
    *mut SQLINTEGER,
) -> SQLRETURN;
type GetDescRecFn = unsafe extern "system" fn(
    SQLHDESC,
    SQLSMALLINT,
    *mut SQLCHAR,
    SQLSMALLINT,
    *mut SQLSMALLINT,
    *mut SQLSMALLINT,
    *mut SQLSMALLINT,
    *mut SQLLEN,
    *mut SQLSMALLINT,
    *mut SQLSMALLINT,
    *mut SQLSMALLINT,
) -> SQLRETURN;
type GetDescRecWFn = unsafe extern "system" fn(
    SQLHDESC,
    SQLSMALLINT,
    *mut SQLWCHAR,
    SQLSMALLINT,
    *mut SQLSMALLINT,
    *mut SQLSMALLINT,
    *mut SQLSMALLINT,
    *mut SQLLEN,
    *mut SQLSMALLINT,
    *mut SQLSMALLINT,
    *mut SQLSMALLINT,
) -> SQLRETURN;
type SetDescFieldFn = unsafe extern "system" fn(
    SQLHDESC,
    SQLSMALLINT,
    SQLSMALLINT,
    SQLPOINTER,
    SQLINTEGER,
) -> SQLRETURN;
type SetDescFieldWFn = unsafe extern "system" fn(
    SQLHDESC,
    SQLSMALLINT,
    SQLSMALLINT,
    SQLPOINTER,
    SQLINTEGER,
) -> SQLRETURN;
type SetDescRecFn = unsafe extern "system" fn(
    SQLHDESC,
    SQLSMALLINT,
    SQLSMALLINT,
    SQLSMALLINT,
    SQLLEN,
    SQLSMALLINT,
    SQLSMALLINT,
    SQLPOINTER,
    *mut SQLLEN,
    *mut SQLLEN,
) -> SQLRETURN;
type CopyDescFn = unsafe extern "system" fn(SQLHDESC, SQLHDESC) -> SQLRETURN;
type GetDiagFieldFn = unsafe extern "system" fn(
    SQLSMALLINT,
    SQLHANDLE,
    SQLSMALLINT,
    SQLSMALLINT,
    SQLPOINTER,
    SQLSMALLINT,
    *mut SQLSMALLINT,
) -> SQLRETURN;
type GetDiagRecFn = unsafe extern "system" fn(
    SQLSMALLINT,
    SQLHANDLE,
    SQLSMALLINT,
    *mut SQLCHAR,
    *mut SQLINTEGER,
    *mut SQLCHAR,
    SQLSMALLINT,
    *mut SQLSMALLINT,
) -> SQLRETURN;

/// Uses the built `flex_odbc.dll`, loaded at runtime.
pub struct DllDriver {
    path: PathBuf,
    _library: Library,
    alloc: AllocHandleFn,
    free: FreeHandleFn,
    cancel_handle: CancelHandleFn,
    cancel: CancelFn,
    complete_async: CompleteAsyncFn,
    set_env_attr: SetEnvAttrFn,
    set_connect_attr: SetConnectAttrFn,
    driver_connect: DriverConnectFn,
    connect: SqlConnectFn,
    disconnect: DisconnectFn,
    prepare: ExecDirectFn,
    describe_param: DescribeParamFn,
    num_params: NumParamsFn,
    exec_direct: ExecDirectFn,
    exec_direct_w: ExecDirectWFn,
    execute: ExecuteFn,
    more_results: MoreResultsFn,
    param_data: ParamDataFn,
    put_data: PutDataFn,
    fetch: FetchFn,
    fetch_scroll: FetchScrollFn,
    extended_fetch: ExtendedFetchFn,
    bind_col: BindColFn,
    bind_parameter: BindParameterFn,
    bound: BoundBuffers,
    parameters: ParamBuffers,
    rowset: RowsetBuffers,
    get_stmt_attr: StmtAttrFn,
    set_stmt_attr: StmtAttrFn,
    get_desc_field: GetDescFieldFn,
    get_desc_field_w: GetDescFieldWFn,
    get_desc_rec: GetDescRecFn,
    get_desc_rec_w: GetDescRecWFn,
    set_desc_field: SetDescFieldFn,
    set_desc_field_w: SetDescFieldWFn,
    set_desc_rec: SetDescRecFn,
    copy_desc: CopyDescFn,
    num_result_cols: NumResultColsFn,
    describe_col: DescribeColFn,
    col_attribute: ColAttributeFn,
    col_attribute_w: ColAttributeFn,
    row_count: RowCountFn,
    get_type_info: GetTypeInfoFn,
    tables: TablesFn,
    columns: ColumnsFn,
    primary_keys: PrimaryKeysFn,
    foreign_keys: ForeignKeysFn,
    statistics: StatisticsFn,
    special_columns: SpecialColumnsFn,
    procedures: ProceduresFn,
    table_privileges: TablePrivilegesFn,
    column_privileges: ColumnPrivilegesFn,
    procedure_columns: ProcedureColumnsFn,
    get_info: GetInfoFn,
    get_functions: GetFunctionsFn,
    get_data: GetDataFn,
    free_stmt: FreeStmtFn,
    close_cursor: CloseCursorFn,
    set_cursor_name: SetCursorNameFn,
    set_cursor_name_w: SetCursorNameWFn,
    get_cursor_name: GetCursorNameFn,
    get_cursor_name_w: GetCursorNameWFn,
    native_sql: NativeSqlFn,
    native_sql_w: NativeSqlWFn,
    get_diag_rec: GetDiagRecFn,
    get_diag_field: GetDiagFieldFn,
}

impl DllDriver {
    pub fn load(path: &Path) -> Result<Self, String> {
        // SAFETY: loading the driver DLL is inherently unsafe; the symbols are
        // resolved with the signatures the driver exports.
        let library = unsafe { Library::new(path) }
            .map_err(|error| format!("could not load {}: {error}", path.display()))?;

        let alloc = *unsafe { library.get::<AllocHandleFn>(b"SQLAllocHandle\0") }
            .map_err(|error| format!("missing SQLAllocHandle: {error}"))?;
        let free = *unsafe { library.get::<FreeHandleFn>(b"SQLFreeHandle\0") }
            .map_err(|error| format!("missing SQLFreeHandle: {error}"))?;
        let cancel_handle = *unsafe { library.get::<CancelHandleFn>(b"SQLCancelHandle\0") }
            .map_err(|error| format!("missing SQLCancelHandle: {error}"))?;
        let cancel = *unsafe { library.get::<CancelFn>(b"SQLCancel\0") }
            .map_err(|error| format!("missing SQLCancel: {error}"))?;
        let complete_async = *unsafe { library.get::<CompleteAsyncFn>(b"SQLCompleteAsync\0") }
            .map_err(|error| format!("missing SQLCompleteAsync: {error}"))?;
        let set_env_attr = *unsafe { library.get::<SetEnvAttrFn>(b"SQLSetEnvAttr\0") }
            .map_err(|error| format!("missing SQLSetEnvAttr: {error}"))?;
        let set_connect_attr = *unsafe { library.get::<SetConnectAttrFn>(b"SQLSetConnectAttr\0") }
            .map_err(|error| format!("missing SQLSetConnectAttr: {error}"))?;
        let driver_connect = *unsafe { library.get::<DriverConnectFn>(b"SQLDriverConnect\0") }
            .map_err(|error| format!("missing SQLDriverConnect: {error}"))?;
        let connect = *unsafe { library.get::<SqlConnectFn>(b"SQLConnect\0") }
            .map_err(|error| format!("missing SQLConnect: {error}"))?;
        let disconnect = *unsafe { library.get::<DisconnectFn>(b"SQLDisconnect\0") }
            .map_err(|error| format!("missing SQLDisconnect: {error}"))?;
        let prepare = *unsafe { library.get::<ExecDirectFn>(b"SQLPrepare\0") }
            .map_err(|error| format!("missing SQLPrepare: {error}"))?;
        let describe_param = *unsafe { library.get::<DescribeParamFn>(b"SQLDescribeParam\0") }
            .map_err(|error| format!("missing SQLDescribeParam: {error}"))?;
        let num_params = *unsafe { library.get::<NumParamsFn>(b"SQLNumParams\0") }
            .map_err(|error| format!("missing SQLNumParams: {error}"))?;
        let exec_direct = *unsafe { library.get::<ExecDirectFn>(b"SQLExecDirect\0") }
            .map_err(|error| format!("missing SQLExecDirect: {error}"))?;
        let exec_direct_w = *unsafe { library.get::<ExecDirectWFn>(b"SQLExecDirectW\0") }
            .map_err(|error| format!("missing SQLExecDirectW: {error}"))?;
        let execute = *unsafe { library.get::<ExecuteFn>(b"SQLExecute\0") }
            .map_err(|error| format!("missing SQLExecute: {error}"))?;
        let more_results = *unsafe { library.get::<MoreResultsFn>(b"SQLMoreResults\0") }
            .map_err(|error| format!("missing SQLMoreResults: {error}"))?;
        let param_data = *unsafe { library.get::<ParamDataFn>(b"SQLParamData\0") }
            .map_err(|error| format!("missing SQLParamData: {error}"))?;
        let put_data = *unsafe { library.get::<PutDataFn>(b"SQLPutData\0") }
            .map_err(|error| format!("missing SQLPutData: {error}"))?;
        let fetch = *unsafe { library.get::<FetchFn>(b"SQLFetch\0") }
            .map_err(|error| format!("missing SQLFetch: {error}"))?;
        let fetch_scroll = *unsafe { library.get::<FetchScrollFn>(b"SQLFetchScroll\0") }
            .map_err(|error| format!("missing SQLFetchScroll: {error}"))?;
        let extended_fetch = *unsafe { library.get::<ExtendedFetchFn>(b"SQLExtendedFetch\0") }
            .map_err(|error| format!("missing SQLExtendedFetch: {error}"))?;
        let bind_col = *unsafe { library.get::<BindColFn>(b"SQLBindCol\0") }
            .map_err(|error| format!("missing SQLBindCol: {error}"))?;
        let bind_parameter = *unsafe { library.get::<BindParameterFn>(b"SQLBindParameter\0") }
            .map_err(|error| format!("missing SQLBindParameter: {error}"))?;
        let get_stmt_attr = *unsafe { library.get::<StmtAttrFn>(b"SQLGetStmtAttr\0") }
            .map_err(|error| format!("missing SQLGetStmtAttr: {error}"))?;
        let set_stmt_attr = *unsafe { library.get::<StmtAttrFn>(b"SQLSetStmtAttr\0") }
            .map_err(|error| format!("missing SQLSetStmtAttr: {error}"))?;
        let get_desc_field = *unsafe { library.get::<GetDescFieldFn>(b"SQLGetDescField\0") }
            .map_err(|error| format!("missing SQLGetDescField: {error}"))?;
        let get_desc_field_w = *unsafe { library.get::<GetDescFieldWFn>(b"SQLGetDescFieldW\0") }
            .map_err(|error| format!("missing SQLGetDescFieldW: {error}"))?;
        let get_desc_rec = *unsafe { library.get::<GetDescRecFn>(b"SQLGetDescRec\0") }
            .map_err(|error| format!("missing SQLGetDescRec: {error}"))?;
        let get_desc_rec_w = *unsafe { library.get::<GetDescRecWFn>(b"SQLGetDescRecW\0") }
            .map_err(|error| format!("missing SQLGetDescRecW: {error}"))?;
        let set_desc_field = *unsafe { library.get::<SetDescFieldFn>(b"SQLSetDescField\0") }
            .map_err(|error| format!("missing SQLSetDescField: {error}"))?;
        let set_desc_field_w = *unsafe { library.get::<SetDescFieldWFn>(b"SQLSetDescFieldW\0") }
            .map_err(|error| format!("missing SQLSetDescFieldW: {error}"))?;
        let set_desc_rec = *unsafe { library.get::<SetDescRecFn>(b"SQLSetDescRec\0") }
            .map_err(|error| format!("missing SQLSetDescRec: {error}"))?;
        let copy_desc = *unsafe { library.get::<CopyDescFn>(b"SQLCopyDesc\0") }
            .map_err(|error| format!("missing SQLCopyDesc: {error}"))?;
        let num_result_cols = *unsafe { library.get::<NumResultColsFn>(b"SQLNumResultCols\0") }
            .map_err(|error| format!("missing SQLNumResultCols: {error}"))?;
        let describe_col = *unsafe { library.get::<DescribeColFn>(b"SQLDescribeCol\0") }
            .map_err(|error| format!("missing SQLDescribeCol: {error}"))?;
        let col_attribute = *unsafe { library.get::<ColAttributeFn>(b"SQLColAttribute\0") }
            .map_err(|error| format!("missing SQLColAttribute: {error}"))?;
        let col_attribute_w = *unsafe { library.get::<ColAttributeFn>(b"SQLColAttributeW\0") }
            .map_err(|error| format!("missing SQLColAttributeW: {error}"))?;
        let row_count = *unsafe { library.get::<RowCountFn>(b"SQLRowCount\0") }
            .map_err(|error| format!("missing SQLRowCount: {error}"))?;
        let get_type_info = *unsafe { library.get::<GetTypeInfoFn>(b"SQLGetTypeInfo\0") }
            .map_err(|error| format!("missing SQLGetTypeInfo: {error}"))?;
        let tables = *unsafe { library.get::<TablesFn>(b"SQLTables\0") }
            .map_err(|error| format!("missing SQLTables: {error}"))?;
        let columns = *unsafe { library.get::<ColumnsFn>(b"SQLColumns\0") }
            .map_err(|error| format!("missing SQLColumns: {error}"))?;
        let primary_keys = *unsafe { library.get::<PrimaryKeysFn>(b"SQLPrimaryKeys\0") }
            .map_err(|error| format!("missing SQLPrimaryKeys: {error}"))?;
        let foreign_keys = *unsafe { library.get::<ForeignKeysFn>(b"SQLForeignKeys\0") }
            .map_err(|error| format!("missing SQLForeignKeys: {error}"))?;
        let statistics = *unsafe { library.get::<StatisticsFn>(b"SQLStatistics\0") }
            .map_err(|error| format!("missing SQLStatistics: {error}"))?;
        let special_columns = *unsafe { library.get::<SpecialColumnsFn>(b"SQLSpecialColumns\0") }
            .map_err(|error| format!("missing SQLSpecialColumns: {error}"))?;
        let procedures = *unsafe { library.get::<ProceduresFn>(b"SQLProcedures\0") }
            .map_err(|error| format!("missing SQLProcedures: {error}"))?;
        let table_privileges =
            *unsafe { library.get::<TablePrivilegesFn>(b"SQLTablePrivileges\0") }
                .map_err(|error| format!("missing SQLTablePrivileges: {error}"))?;
        let column_privileges =
            *unsafe { library.get::<ColumnPrivilegesFn>(b"SQLColumnPrivileges\0") }
                .map_err(|error| format!("missing SQLColumnPrivileges: {error}"))?;
        let procedure_columns =
            *unsafe { library.get::<ProcedureColumnsFn>(b"SQLProcedureColumns\0") }
                .map_err(|error| format!("missing SQLProcedureColumns: {error}"))?;
        let get_info = *unsafe { library.get::<GetInfoFn>(b"SQLGetInfo\0") }
            .map_err(|error| format!("missing SQLGetInfo: {error}"))?;
        let get_functions = *unsafe { library.get::<GetFunctionsFn>(b"SQLGetFunctions\0") }
            .map_err(|error| format!("missing SQLGetFunctions: {error}"))?;
        let get_data = *unsafe { library.get::<GetDataFn>(b"SQLGetData\0") }
            .map_err(|error| format!("missing SQLGetData: {error}"))?;
        let free_stmt = *unsafe { library.get::<FreeStmtFn>(b"SQLFreeStmt\0") }
            .map_err(|error| format!("missing SQLFreeStmt: {error}"))?;
        let close_cursor = *unsafe { library.get::<CloseCursorFn>(b"SQLCloseCursor\0") }
            .map_err(|error| format!("missing SQLCloseCursor: {error}"))?;
        let set_cursor_name = *unsafe { library.get::<SetCursorNameFn>(b"SQLSetCursorName\0") }
            .map_err(|error| format!("missing SQLSetCursorName: {error}"))?;
        let set_cursor_name_w = *unsafe { library.get::<SetCursorNameWFn>(b"SQLSetCursorNameW\0") }
            .map_err(|error| format!("missing SQLSetCursorNameW: {error}"))?;
        let get_cursor_name = *unsafe { library.get::<GetCursorNameFn>(b"SQLGetCursorName\0") }
            .map_err(|error| format!("missing SQLGetCursorName: {error}"))?;
        let get_cursor_name_w = *unsafe { library.get::<GetCursorNameWFn>(b"SQLGetCursorNameW\0") }
            .map_err(|error| format!("missing SQLGetCursorNameW: {error}"))?;
        let native_sql = *unsafe { library.get::<NativeSqlFn>(b"SQLNativeSql\0") }
            .map_err(|error| format!("missing SQLNativeSql: {error}"))?;
        let native_sql_w = *unsafe { library.get::<NativeSqlWFn>(b"SQLNativeSqlW\0") }
            .map_err(|error| format!("missing SQLNativeSqlW: {error}"))?;
        let get_diag_rec = *unsafe { library.get::<GetDiagRecFn>(b"SQLGetDiagRec\0") }
            .map_err(|error| format!("missing SQLGetDiagRec: {error}"))?;
        let get_diag_field = *unsafe { library.get::<GetDiagFieldFn>(b"SQLGetDiagField\0") }
            .map_err(|error| format!("missing SQLGetDiagField: {error}"))?;

        Ok(Self {
            path: path.to_path_buf(),
            _library: library,
            alloc,
            free,
            cancel_handle,
            cancel,
            complete_async,
            set_env_attr,
            set_connect_attr,
            driver_connect,
            connect,
            disconnect,
            prepare,
            describe_param,
            num_params,
            exec_direct,
            exec_direct_w,
            execute,
            more_results,
            param_data,
            put_data,
            fetch,
            fetch_scroll,
            extended_fetch,
            bind_col,
            bind_parameter,
            bound: BoundBuffers::default(),
            parameters: ParamBuffers::default(),
            rowset: RowsetBuffers::default(),
            get_stmt_attr,
            set_stmt_attr,
            get_desc_field,
            get_desc_field_w,
            get_desc_rec,
            get_desc_rec_w,
            set_desc_field,
            set_desc_field_w,
            set_desc_rec,
            copy_desc,
            num_result_cols,
            describe_col,
            col_attribute,
            col_attribute_w,
            row_count,
            get_type_info,
            tables,
            columns,
            primary_keys,
            foreign_keys,
            statistics,
            special_columns,
            procedures,
            table_privileges,
            column_privileges,
            procedure_columns,
            get_info,
            get_functions,
            get_data,
            free_stmt,
            close_cursor,
            set_cursor_name,
            set_cursor_name_w,
            get_cursor_name,
            get_cursor_name_w,
            native_sql,
            native_sql_w,
            get_diag_rec,
            get_diag_field,
        })
    }

    /// The path this driver loaded.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Inject the test-only trust roots into the DLL this driver loaded.
    ///
    /// The path is passed explicitly, so the guard targets the same module this
    /// driver drives rather than a discovery through `FLEX_ODBC_DLL`.
    pub fn install_trust_roots(&self, pem: &[u8]) -> Result<DllTrustRootsGuard, String> {
        DllTrustRootsGuard::install_for(&self.path, pem)
    }

    /// The ARD row array size read through the loaded DLL.
    fn rowset_size(&self, stmt: SQLHSTMT) -> usize {
        let mut rowset_size: SQLULEN = 0;
        // SAFETY: the statement handle is live and the output buffer is valid.
        let attr_return = unsafe {
            (self.get_stmt_attr)(
                stmt,
                SQL_ATTR_ROW_ARRAY_SIZE,
                (&mut rowset_size as *mut SQLULEN).cast(),
                0,
                std::ptr::null_mut(),
            )
        };
        if success(attr_return) && rowset_size as usize > 0 {
            rowset_size as usize
        } else {
            1
        }
    }
}

impl DriverApi for DllDriver {
    fn alloc_handle(&self, handle_type: SQLSMALLINT, input: SQLHANDLE) -> (SQLRETURN, SQLHANDLE) {
        let mut output: SQLHANDLE = std::ptr::null_mut();
        // SAFETY: the input handle is valid for the handle type and the output
        // pointer is valid.
        let return_code = unsafe { (self.alloc)(handle_type, input, &mut output) };
        (return_code, output)
    }

    fn set_env_attr(&self, env: SQLHENV, attribute: SQLINTEGER, value: SQLLEN) -> SQLRETURN {
        // SAFETY: the handle is live and ValuePtr is the integer value itself.
        unsafe { (self.set_env_attr)(env, attribute, value as SQLPOINTER, 0) }
    }

    fn set_connect_attr(
        &self,
        dbc: SQLHDBC,
        attribute: SQLINTEGER,
        value: SQLPOINTER,
        string_length: SQLINTEGER,
    ) -> SQLRETURN {
        // SAFETY: the handle is live and ValuePtr is forwarded as captured.
        unsafe { (self.set_connect_attr)(dbc, attribute, value, string_length) }
    }

    fn set_stmt_attr(
        &self,
        stmt: SQLHSTMT,
        attribute: SQLINTEGER,
        value: SQLPOINTER,
        string_length: SQLINTEGER,
    ) -> SQLRETURN {
        // SAFETY: the statement handle is live and ValuePtr is forwarded as
        // captured; the trailing pointer is the harness's shared five-argument
        // StmtAttrFn convention, not an SQLSetStmtAttr length argument.
        unsafe { (self.set_stmt_attr)(stmt, attribute, value, string_length, std::ptr::null_mut()) }
    }

    fn driver_connect(
        &self,
        dbc: SQLHDBC,
        input: &mut [u8],
        out: &mut [u8],
    ) -> (SQLRETURN, SQLSMALLINT) {
        let mut out_len: SQLSMALLINT = 0;
        // SAFETY: input is NUL-terminated and out is writable for its length.
        let return_code = unsafe {
            (self.driver_connect)(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                SQL_NTS_LEN,
                out.as_mut_ptr(),
                out.len() as SQLSMALLINT,
                &mut out_len,
                SQL_DRIVER_NOPROMPT,
            )
        };
        (return_code, out_len)
    }

    fn connect(
        &self,
        dbc: SQLHDBC,
        server: &mut [u8],
        user: Option<&mut [u8]>,
        auth: Option<&mut [u8]>,
    ) -> SQLRETURN {
        let (user_ptr, user_len) = connect_argument(user);
        let (auth_ptr, auth_len) = connect_argument(auth);
        // SAFETY: the server buffer is NUL-terminated; user and auth are either
        // NUL-terminated or null with length zero.
        unsafe {
            (self.connect)(
                dbc,
                server.as_mut_ptr(),
                SQL_NTS_LEN,
                user_ptr,
                user_len,
                auth_ptr,
                auth_len,
            )
        }
    }

    fn disconnect(&self, dbc: SQLHDBC) -> SQLRETURN {
        // SAFETY: the handle is live.
        unsafe { (self.disconnect)(dbc) }
    }

    fn prepare(&self, stmt: SQLHSTMT, text: Option<&mut [u8]>, length: SQLINTEGER) -> SQLRETURN {
        let pointer = text.map_or(std::ptr::null_mut(), |bytes| bytes.as_mut_ptr());
        // SAFETY: the statement handle is live and the text buffer (when
        // present) is readable for the supplied length or NUL-terminated.
        unsafe { (self.prepare)(stmt, pointer, length) }
    }

    fn describe_param(
        &self,
        stmt: SQLHSTMT,
        parameter_number: SQLUSMALLINT,
    ) -> (SQLRETURN, SQLSMALLINT, SQLULEN, SQLSMALLINT, SQLSMALLINT) {
        let mut data_type: SQLSMALLINT = 0;
        let mut column_size: SQLULEN = 0;
        let mut decimal_digits: SQLSMALLINT = 0;
        let mut nullable: SQLSMALLINT = 0;
        // SAFETY: the statement handle is live and every output pointer is
        // valid.
        let return_code = unsafe {
            (self.describe_param)(
                stmt,
                parameter_number,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            )
        };
        (
            return_code,
            data_type,
            column_size,
            decimal_digits,
            nullable,
        )
    }

    fn num_params(&self, stmt: SQLHSTMT) -> (SQLRETURN, SQLSMALLINT) {
        let mut count: SQLSMALLINT = 0;
        // SAFETY: the statement handle is live and the output pointer is valid.
        let return_code = unsafe { (self.num_params)(stmt, &mut count) };
        (return_code, count)
    }

    fn exec_direct(
        &self,
        stmt: SQLHSTMT,
        text: Option<&mut [u8]>,
        length: SQLINTEGER,
    ) -> SQLRETURN {
        let pointer = text.map_or(std::ptr::null_mut(), |bytes| bytes.as_mut_ptr());
        // SAFETY: the statement handle is live and the text buffer (when
        // present) is readable for the supplied length or NUL-terminated.
        unsafe { (self.exec_direct)(stmt, pointer, length) }
    }

    fn execute(&self, stmt: SQLHSTMT) -> SQLRETURN {
        // SAFETY: the statement handle is live.
        unsafe { (self.execute)(stmt) }
    }

    fn more_results(&self, stmt: SQLHSTMT) -> SQLRETURN {
        // SAFETY: the statement handle is live.
        unsafe { (self.more_results)(stmt) }
    }

    fn param_data(&self, stmt: SQLHSTMT) -> (SQLRETURN, usize) {
        let param_data = self.param_data;
        let mut value: SQLPOINTER = std::ptr::null_mut();
        // SAFETY: the statement handle is live and the output cell is valid.
        let return_code = unsafe { param_data(stmt, &mut value) };
        (return_code, value as usize)
    }

    fn put_data(&self, stmt: SQLHSTMT, data: Option<&[u8]>, length: SQLLEN) -> SQLRETURN {
        let put_data = self.put_data;
        let pointer = data.map_or(std::ptr::null_mut(), |data| data.as_ptr().cast_mut().cast());
        // SAFETY: the statement handle is live and the data pointer is valid
        // for the length the caller chose.
        unsafe { put_data(stmt, pointer, length) }
    }

    fn fetch(&self, stmt: SQLHSTMT) -> SQLRETURN {
        // SAFETY: the statement handle is live.
        unsafe { (self.fetch)(stmt) }
    }

    fn bind_col(
        &self,
        stmt: SQLHSTMT,
        column: SQLUSMALLINT,
        target_type: SQLSMALLINT,
        buffer_length: SQLLEN,
        target: bool,
        indicator: bool,
    ) -> SQLRETURN {
        let bind = self.bind_col;
        // SAFETY: the statement is live and the buffers are owned by this
        // driver for as long as the binding exists.
        unsafe {
            bind_retained(
                &self.bound,
                |target_value, buffer_length, indicator_ptr| {
                    bind(
                        stmt,
                        column,
                        target_type,
                        target_value,
                        buffer_length,
                        indicator_ptr,
                    )
                },
                stmt,
                column,
                target_type,
                buffer_length,
                target,
                indicator,
            )
        }
    }

    fn fetch_bound(&self, stmt: SQLHSTMT) -> (SQLRETURN, Vec<BoundValue>) {
        // SAFETY: the statement handle is live.
        let return_code = unsafe { (self.fetch)(stmt) };
        fetch_bound_values(&self.bound, return_code, stmt)
    }

    fn fetch_scroll(
        &self,
        stmt: SQLHSTMT,
        fetch_orientation: SQLSMALLINT,
        fetch_offset: SQLLEN,
    ) -> (
        SQLRETURN,
        Vec<BoundValue>,
        Option<SQLULEN>,
        Vec<SQLUSMALLINT>,
    ) {
        // Read the rowset size before the fetch: SQLGetStmtAttr clears the
        // statement's diagnostics, and a failing fetch's SQLSTATE must survive.
        let rowset_size = self.rowset_size(stmt);
        // SAFETY: the statement handle is live.
        let return_code = unsafe { (self.fetch_scroll)(stmt, fetch_orientation, fetch_offset) };
        let bindings = if success(return_code) {
            self.bound.snapshot(stmt)
        } else {
            Vec::new()
        };
        (
            return_code,
            bindings,
            self.rowset.fetched(stmt),
            self.rowset.statuses(stmt, rowset_size),
        )
    }

    fn extended_fetch(
        &self,
        stmt: SQLHSTMT,
        fetch_orientation: SQLUSMALLINT,
        fetch_offset: SQLLEN,
    ) -> ExtendedFetchOutcome {
        // Read the rowset size before the fetch: SQLGetStmtAttr clears the
        // statement's diagnostics, and a failing fetch's SQLSTATE must survive.
        let rowset_size = self.rowset_size(stmt);
        let extended_fetch = self.extended_fetch;
        extended_fetch_outcome(
            stmt,
            rowset_size,
            fetch_orientation,
            fetch_offset,
            |orientation, offset, row_count, row_status| {
                // SAFETY: the statement is live and both output buffers are
                // sized for the current rowset.
                unsafe { extended_fetch(stmt, orientation, offset, row_count, row_status) }
            },
            &self.bound,
            &self.rowset,
        )
    }

    fn set_stmt_attr_row_status_ptr(&self, stmt: SQLHSTMT) -> SQLRETURN {
        let pointer = self.rowset.set_row_status(stmt).cast();
        // SAFETY: the statement handle is live and the pointer is a retained
        // cell owned by this driver.
        unsafe {
            (self.set_stmt_attr)(
                stmt,
                SQL_ATTR_ROW_STATUS_PTR,
                pointer,
                0,
                std::ptr::null_mut(),
            )
        }
    }

    fn set_stmt_attr_rows_fetched_ptr(&self, stmt: SQLHSTMT) -> SQLRETURN {
        let pointer = self.rowset.set_rows_fetched(stmt).cast();
        // SAFETY: the statement handle is live and the pointer is a retained
        // cell owned by this driver.
        unsafe {
            (self.set_stmt_attr)(
                stmt,
                SQL_ATTR_ROWS_FETCHED_PTR,
                pointer,
                0,
                std::ptr::null_mut(),
            )
        }
    }

    fn set_stmt_attr_row_bind_offset_ptr(&self, stmt: SQLHSTMT, offset: isize) -> SQLRETURN {
        let pointer = self.bound.set_bind_offset(stmt, offset).cast();
        // SAFETY: the statement handle is live and the pointer is a retained
        // cell owned by this driver.
        unsafe {
            (self.set_stmt_attr)(
                stmt,
                SQL_ATTR_ROW_BIND_OFFSET_PTR,
                pointer,
                0,
                std::ptr::null_mut(),
            )
        }
    }

    fn set_stmt_attr_fetch_bookmark_ptr(
        &self,
        stmt: SQLHSTMT,
        source: FetchBookmarkSource,
    ) -> SQLRETURN {
        let pointer = self.bound.fetch_bookmark_pointer(stmt, source);
        // SAFETY: the statement handle is live and the pointer is a retained
        // cell owned by this driver.
        unsafe {
            (self.set_stmt_attr)(
                stmt,
                SQL_ATTR_FETCH_BOOKMARK_PTR,
                pointer,
                0,
                std::ptr::null_mut(),
            )
        }
    }

    fn bind_parameter(
        &self,
        stmt: SQLHSTMT,
        parameter: SQLUSMALLINT,
        input_output_type: SQLSMALLINT,
        value_type: SQLSMALLINT,
        parameter_type: SQLSMALLINT,
        column_size: SQLULEN,
        decimal_digits: SQLSMALLINT,
        value: ParameterValuePointer,
        buffer_length: Option<SQLLEN>,
        indicator: Option<SQLLEN>,
    ) -> SQLRETURN {
        let bind = self.bind_parameter;
        // SAFETY: the statement is live and the buffers are owned by this
        // driver for as long as the binding exists.
        unsafe {
            bind_parameter_retained(
                &self.parameters,
                |data, length, indicator_ptr| {
                    bind(
                        stmt,
                        parameter,
                        input_output_type,
                        value_type,
                        parameter_type,
                        column_size,
                        decimal_digits,
                        data,
                        length,
                        indicator_ptr,
                    )
                },
                stmt,
                parameter,
                value_type,
                value,
                buffer_length,
                indicator,
            )
        }
    }

    fn bind_parameter_value(
        &self,
        stmt: SQLHSTMT,
        binding: &crate::parameter_baselines::ParameterBinding,
    ) -> SQLRETURN {
        let bind = self.bind_parameter;
        let (data, indicator) =
            parameter_value_bytes(&binding.value, binding.value_type, binding.parameter_type);
        let parameter = binding.number;
        // SAFETY: the statement is live and the buffers are owned by this
        // driver for as long as the binding exists.
        unsafe {
            bind_parameter_value_retained(
                &self.parameters,
                |data, length, indicator_ptr| {
                    bind(
                        stmt,
                        parameter,
                        binding.input_output_type,
                        binding.value_type,
                        binding.parameter_type,
                        binding.column_size,
                        binding.decimal_digits,
                        data,
                        length,
                        indicator_ptr,
                    )
                },
                stmt,
                parameter,
                data,
                indicator,
            )
        }
    }

    fn parameter_output(
        &self,
        stmt: SQLHSTMT,
        parameter: SQLUSMALLINT,
    ) -> Option<(Vec<u8>, SQLLEN)> {
        self.parameters.read(stmt, parameter)
    }

    fn get_stmt_attr_handle(&self, stmt: SQLHSTMT, attribute: SQLINTEGER) -> (SQLRETURN, SQLHDESC) {
        let mut handle: SQLHDESC = std::ptr::null_mut();
        // SAFETY: the statement handle is live and the output buffer is valid.
        let return_code = unsafe {
            (self.get_stmt_attr)(
                stmt,
                attribute,
                (&mut handle as *mut SQLHDESC).cast(),
                0,
                std::ptr::null_mut(),
            )
        };
        (return_code, handle)
    }

    fn set_stmt_attr_handle(
        &self,
        stmt: SQLHSTMT,
        attribute: SQLINTEGER,
        value: Option<SQLHDESC>,
    ) -> SQLRETURN {
        let pointer = value.map_or(std::ptr::null_mut(), |handle| handle.cast());
        // SAFETY: the statement handle is live and ValuePtr is a handle or null.
        unsafe { (self.set_stmt_attr)(stmt, attribute, pointer, 0, std::ptr::null_mut()) }
    }

    fn get_desc_field_numeric(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        field: SQLSMALLINT,
    ) -> (SQLRETURN, SQLLEN) {
        let mut buffer = [0u8; std::mem::size_of::<SQLLEN>()];
        // SAFETY: the descriptor handle is live and the output buffer is valid.
        let return_code = unsafe {
            (self.get_desc_field)(
                desc,
                rec,
                field,
                buffer.as_mut_ptr().cast(),
                0,
                std::ptr::null_mut(),
            )
        };
        (
            return_code,
            descriptor_numeric_value(field as SQLUSMALLINT, &buffer),
        )
    }

    fn get_desc_field_pointer(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        field: SQLSMALLINT,
    ) -> (SQLRETURN, bool) {
        let mut value: SQLPOINTER = std::ptr::null_mut();
        // SAFETY: the descriptor handle is live and the output buffer is valid.
        let return_code = unsafe {
            (self.get_desc_field)(
                desc,
                rec,
                field,
                (&mut value as *mut SQLPOINTER).cast(),
                0,
                std::ptr::null_mut(),
            )
        };
        (return_code, !value.is_null())
    }

    fn get_desc_field_character(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        field: SQLSMALLINT,
        buffer_length: SQLINTEGER,
    ) -> (SQLRETURN, Option<String>, SQLINTEGER) {
        let mut buffer = vec![0u8; usize::try_from(buffer_length).unwrap_or(0).max(1)];
        let mut length: SQLINTEGER = 0;
        // SAFETY: the descriptor handle is live and the buffer is writable for
        // the non-negative buffer length.
        let return_code = unsafe {
            (self.get_desc_field)(
                desc,
                rec,
                field,
                buffer.as_mut_ptr().cast(),
                buffer_length,
                &mut length,
            )
        };
        let text = if return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO {
            let end = buffer
                .iter()
                .position(|byte| *byte == 0)
                .unwrap_or(buffer.len());
            Some(decode_ansi(&buffer[..end]))
        } else {
            None
        };
        (return_code, text, length)
    }

    fn get_desc_field_numeric_w(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        field: SQLSMALLINT,
    ) -> (SQLRETURN, SQLLEN) {
        let mut buffer = [0u8; std::mem::size_of::<SQLLEN>()];
        // SAFETY: the descriptor handle is live and the output buffer is valid.
        let return_code = unsafe {
            (self.get_desc_field_w)(
                desc,
                rec,
                field,
                buffer.as_mut_ptr().cast(),
                0,
                std::ptr::null_mut(),
            )
        };
        (
            return_code,
            descriptor_numeric_value(field as SQLUSMALLINT, &buffer),
        )
    }

    fn get_desc_field_pointer_w(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        field: SQLSMALLINT,
    ) -> (SQLRETURN, bool) {
        let mut value: SQLPOINTER = std::ptr::null_mut();
        // SAFETY: the descriptor handle is live and the output buffer is valid.
        let return_code = unsafe {
            (self.get_desc_field_w)(
                desc,
                rec,
                field,
                (&mut value as *mut SQLPOINTER).cast(),
                0,
                std::ptr::null_mut(),
            )
        };
        (return_code, !value.is_null())
    }

    fn get_desc_field_character_w(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        field: SQLSMALLINT,
        buffer_length: SQLINTEGER,
        null_buffer: bool,
    ) -> (SQLRETURN, Option<String>, SQLINTEGER) {
        let units = usize::try_from(buffer_length).unwrap_or(0).div_ceil(2) + 1;
        let mut buffer = vec![0u16; units];
        let pointer = if null_buffer {
            std::ptr::null_mut()
        } else {
            buffer.as_mut_ptr().cast()
        };
        let mut length: SQLINTEGER = 0;
        // SAFETY: the descriptor handle is live and the buffer is writable for
        // the non-negative byte length.
        let return_code = unsafe {
            (self.get_desc_field_w)(desc, rec, field, pointer, buffer_length, &mut length)
        };
        let text = if return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO {
            if null_buffer {
                None
            } else {
                let end = buffer
                    .iter()
                    .position(|unit| *unit == 0)
                    .unwrap_or(buffer.len());
                Some(String::from_utf16_lossy(&buffer[..end]))
            }
        } else {
            None
        };
        (return_code, text, length)
    }

    #[allow(clippy::too_many_arguments)]
    fn get_desc_rec(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        name: Option<&mut [u8]>,
        buffer_length: SQLSMALLINT,
        string_length: Option<&mut SQLSMALLINT>,
        type_: Option<&mut SQLSMALLINT>,
        sub_type: Option<&mut SQLSMALLINT>,
        length: Option<&mut SQLLEN>,
        precision: Option<&mut SQLSMALLINT>,
        scale: Option<&mut SQLSMALLINT>,
        nullable: Option<&mut SQLSMALLINT>,
    ) -> SQLRETURN {
        let name_pointer = name.map_or(std::ptr::null_mut::<SQLCHAR>(), |buffer| {
            buffer.as_mut_ptr().cast::<SQLCHAR>()
        });
        let string_length_pointer =
            string_length.map_or(std::ptr::null_mut(), |value| value as *mut SQLSMALLINT);
        let type_pointer = type_.map_or(std::ptr::null_mut(), |value| value as *mut SQLSMALLINT);
        let sub_type_pointer =
            sub_type.map_or(std::ptr::null_mut(), |value| value as *mut SQLSMALLINT);
        let length_pointer = length.map_or(std::ptr::null_mut(), |value| value as *mut SQLLEN);
        let precision_pointer =
            precision.map_or(std::ptr::null_mut(), |value| value as *mut SQLSMALLINT);
        let scale_pointer = scale.map_or(std::ptr::null_mut(), |value| value as *mut SQLSMALLINT);
        let nullable_pointer =
            nullable.map_or(std::ptr::null_mut(), |value| value as *mut SQLSMALLINT);
        // SAFETY: the descriptor handle is live and every output pointer is
        // null or writable for its documented width.
        unsafe {
            (self.get_desc_rec)(
                desc,
                rec,
                name_pointer,
                buffer_length,
                string_length_pointer,
                type_pointer,
                sub_type_pointer,
                length_pointer,
                precision_pointer,
                scale_pointer,
                nullable_pointer,
            )
        }
    }

    fn exec_direct_w(&self, stmt: SQLHSTMT, text: &[u16], length: SQLINTEGER) -> SQLRETURN {
        let mut units: Vec<SQLWCHAR> = text.to_vec();
        if length == SQL_NTS_LEN as SQLINTEGER {
            units.push(0);
        }
        // SAFETY: the statement handle is live and the buffer is readable for
        // the supplied unit count or NUL-terminated.
        unsafe { (self.exec_direct_w)(stmt, units.as_mut_ptr(), length) }
    }

    #[allow(clippy::too_many_arguments)]
    fn get_desc_rec_w(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        name: Option<&mut [u16]>,
        buffer_length: SQLSMALLINT,
        string_length: Option<&mut SQLSMALLINT>,
        type_: Option<&mut SQLSMALLINT>,
        sub_type: Option<&mut SQLSMALLINT>,
        length: Option<&mut SQLLEN>,
        precision: Option<&mut SQLSMALLINT>,
        scale: Option<&mut SQLSMALLINT>,
        nullable: Option<&mut SQLSMALLINT>,
    ) -> SQLRETURN {
        let name_pointer = name.map_or(std::ptr::null_mut::<SQLWCHAR>(), |buffer| {
            buffer.as_mut_ptr()
        });
        let string_length_pointer =
            string_length.map_or(std::ptr::null_mut(), |value| value as *mut SQLSMALLINT);
        let type_pointer = type_.map_or(std::ptr::null_mut(), |value| value as *mut SQLSMALLINT);
        let sub_type_pointer =
            sub_type.map_or(std::ptr::null_mut(), |value| value as *mut SQLSMALLINT);
        let length_pointer = length.map_or(std::ptr::null_mut(), |value| value as *mut SQLLEN);
        let precision_pointer =
            precision.map_or(std::ptr::null_mut(), |value| value as *mut SQLSMALLINT);
        let scale_pointer = scale.map_or(std::ptr::null_mut(), |value| value as *mut SQLSMALLINT);
        let nullable_pointer =
            nullable.map_or(std::ptr::null_mut(), |value| value as *mut SQLSMALLINT);
        // SAFETY: the descriptor handle is live and every output pointer is
        // null or writable for its documented width.
        unsafe {
            (self.get_desc_rec_w)(
                desc,
                rec,
                name_pointer,
                buffer_length,
                string_length_pointer,
                type_pointer,
                sub_type_pointer,
                length_pointer,
                precision_pointer,
                scale_pointer,
                nullable_pointer,
            )
        }
    }

    fn set_desc_field_numeric(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        field: SQLSMALLINT,
        value: SQLLEN,
        buffer_length: SQLINTEGER,
    ) -> SQLRETURN {
        // The integer value travels in ValuePtr itself.
        let pointer = value as usize as SQLPOINTER;
        // SAFETY: the descriptor handle is live and an integer field ignores the
        // pointer as an address.
        unsafe { (self.set_desc_field)(desc, rec, field, pointer, buffer_length) }
    }

    fn set_desc_field_pointer(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        field: SQLSMALLINT,
        value: Option<SQLPOINTER>,
    ) -> SQLRETURN {
        let pointer = value.unwrap_or(std::ptr::null_mut());
        // SAFETY: the descriptor handle is live and ValuePtr is an address.
        unsafe { (self.set_desc_field)(desc, rec, field, pointer, 0) }
    }

    fn set_desc_field_character(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        field: SQLSMALLINT,
        text: &[u8],
        buffer_length: SQLINTEGER,
    ) -> SQLRETURN {
        // SAFETY: the descriptor handle is live and `text` is readable for its
        // length (it includes the NUL terminator).
        unsafe {
            (self.set_desc_field)(desc, rec, field, text.as_ptr() as SQLPOINTER, buffer_length)
        }
    }

    fn set_desc_field_numeric_w(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        field: SQLSMALLINT,
        value: SQLLEN,
        buffer_length: SQLINTEGER,
    ) -> SQLRETURN {
        // The integer value travels in ValuePtr itself.
        let pointer = value as usize as SQLPOINTER;
        // SAFETY: the descriptor handle is live and an integer field ignores the
        // pointer as an address.
        unsafe { (self.set_desc_field_w)(desc, rec, field, pointer, buffer_length) }
    }

    fn set_desc_field_pointer_w(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        field: SQLSMALLINT,
        value: Option<SQLPOINTER>,
    ) -> SQLRETURN {
        let pointer = value.unwrap_or(std::ptr::null_mut());
        // SAFETY: the descriptor handle is live and ValuePtr is an address.
        unsafe { (self.set_desc_field_w)(desc, rec, field, pointer, 0) }
    }

    fn set_desc_field_character_w(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        field: SQLSMALLINT,
        text: &[u16],
        buffer_length: SQLINTEGER,
    ) -> SQLRETURN {
        // SAFETY: the descriptor handle is live and `text` is readable for its
        // unit length (it includes the NUL unit).
        unsafe {
            (self.set_desc_field_w)(desc, rec, field, text.as_ptr() as SQLPOINTER, buffer_length)
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn set_desc_rec(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        type_code: SQLSMALLINT,
        sub_type: SQLSMALLINT,
        length: SQLLEN,
        precision: SQLSMALLINT,
        scale: SQLSMALLINT,
        data_ptr: Option<SQLPOINTER>,
        string_length_ptr: Option<SQLPOINTER>,
        indicator_ptr: Option<SQLPOINTER>,
    ) -> SQLRETURN {
        let data = data_ptr.unwrap_or(std::ptr::null_mut());
        let string_length = string_length_ptr
            .unwrap_or(std::ptr::null_mut())
            .cast::<SQLLEN>();
        let indicator = indicator_ptr
            .unwrap_or(std::ptr::null_mut())
            .cast::<SQLLEN>();
        // SAFETY: the descriptor handle is live; the pointers are caller-owned
        // addresses that SQLSetDescRec stores without dereferencing.
        unsafe {
            (self.set_desc_rec)(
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

    fn copy_desc(&self, source: SQLHDESC, target: SQLHDESC) -> SQLRETURN {
        // SAFETY: both descriptor handles are live.
        unsafe { (self.copy_desc)(source, target) }
    }

    fn num_result_cols(&self, stmt: SQLHSTMT) -> (SQLRETURN, SQLSMALLINT) {
        let mut count: SQLSMALLINT = 0;
        // SAFETY: the statement handle is live and the output pointer is valid.
        let return_code = unsafe { (self.num_result_cols)(stmt, &mut count) };
        (return_code, count)
    }

    fn num_result_cols_null_output(&self, stmt: SQLHSTMT) -> SQLRETURN {
        // SAFETY: the statement handle is live; the driver must not write
        // through the null output pointer.
        unsafe { (self.num_result_cols)(stmt, std::ptr::null_mut()) }
    }

    fn describe_col(
        &self,
        stmt: SQLHSTMT,
        column: SQLUSMALLINT,
        buffer_length: SQLSMALLINT,
        null_name: bool,
    ) -> (
        SQLRETURN,
        Option<String>,
        SQLSMALLINT,
        SQLSMALLINT,
        SQLULEN,
        SQLSMALLINT,
        SQLSMALLINT,
    ) {
        let length = usize::try_from(buffer_length).unwrap_or(0);
        let mut buffer = vec![0u8; length];
        let pointer = if null_name {
            std::ptr::null_mut()
        } else {
            buffer.as_mut_ptr().cast()
        };
        let mut name_length: SQLSMALLINT = 0;
        let mut data_type: SQLSMALLINT = 0;
        let mut column_size: SQLULEN = 0;
        let mut decimal_digits: SQLSMALLINT = 0;
        let mut nullable: SQLSMALLINT = 0;
        // SAFETY: the statement handle is live, the name buffer is writable for
        // `buffer_length` (or null when `null_name`), and the output pointers
        // are valid.
        let return_code = unsafe {
            (self.describe_col)(
                stmt,
                column,
                pointer,
                buffer_length,
                &mut name_length,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            )
        };
        let name = describe_col_name(return_code, null_name, &buffer);
        (
            return_code,
            name,
            name_length,
            data_type,
            column_size,
            decimal_digits,
            nullable,
        )
    }

    fn col_attribute_numeric(
        &self,
        stmt: SQLHSTMT,
        column: SQLUSMALLINT,
        field: SQLUSMALLINT,
    ) -> (SQLRETURN, SQLLEN) {
        let mut value: SQLLEN = 0;
        // SAFETY: the statement handle is live and the numeric output pointer
        // is valid; the character arguments are null and unused.
        let return_code = unsafe {
            (self.col_attribute)(
                stmt,
                column,
                field,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                &mut value,
            )
        };
        (return_code, value)
    }

    fn col_attribute_character(
        &self,
        stmt: SQLHSTMT,
        column: SQLUSMALLINT,
        field: SQLUSMALLINT,
        buffer_length: SQLSMALLINT,
        null_buffer: bool,
    ) -> (SQLRETURN, Option<String>, SQLSMALLINT) {
        let length = usize::try_from(buffer_length).unwrap_or(0);
        let mut buffer = vec![0u8; length];
        let pointer = if null_buffer {
            std::ptr::null_mut()
        } else {
            buffer.as_mut_ptr().cast()
        };
        let mut string_length: SQLSMALLINT = 0;
        // SAFETY: the statement handle is live, the character buffer is
        // writable for `buffer_length` (or null), and the output pointers are
        // valid.
        let return_code = unsafe {
            (self.col_attribute)(
                stmt,
                column,
                field,
                pointer,
                buffer_length,
                &mut string_length,
                std::ptr::null_mut(),
            )
        };
        let text = attribute_text(return_code, null_buffer, &buffer);
        (return_code, text, string_length)
    }

    fn col_attribute_character_w(
        &self,
        stmt: SQLHSTMT,
        column: SQLUSMALLINT,
        field: SQLUSMALLINT,
        buffer_length: SQLSMALLINT,
        null_buffer: bool,
    ) -> (SQLRETURN, Option<String>, SQLSMALLINT) {
        let units = usize::try_from(buffer_length)
            .unwrap_or(0)
            .div_ceil(2)
            .max(1);
        let mut buffer = vec![0u16; units];
        let pointer = if null_buffer {
            std::ptr::null_mut()
        } else {
            buffer.as_mut_ptr().cast()
        };
        let mut string_length: SQLSMALLINT = 0;
        // SAFETY: the statement handle is live, the character buffer is
        // writable for `buffer_length` bytes (or null), and the output
        // pointers are valid.
        let return_code = unsafe {
            (self.col_attribute_w)(
                stmt,
                column,
                field,
                pointer,
                buffer_length,
                &mut string_length,
                std::ptr::null_mut(),
            )
        };
        let text = attribute_text_wide(return_code, null_buffer, &buffer);
        (return_code, text, string_length)
    }

    fn row_count(&self, stmt: SQLHSTMT) -> (SQLRETURN, SQLLEN) {
        let mut count: SQLLEN = 0;
        // SAFETY: the statement handle is live and the output pointer is valid.
        let return_code = unsafe { (self.row_count)(stmt, &mut count) };
        (return_code, count)
    }

    fn get_type_info(&self, stmt: SQLHSTMT, data_type: SQLSMALLINT) -> SQLRETURN {
        // SAFETY: the statement handle is live.
        unsafe { (self.get_type_info)(stmt, data_type) }
    }

    fn tables(
        &self,
        stmt: SQLHSTMT,
        mut catalog: FilterArg,
        mut schema: FilterArg,
        mut table: FilterArg,
        mut table_type: FilterArg,
    ) -> SQLRETURN {
        let (catalog_ptr, catalog_len) = catalog.pointer_length();
        let (schema_ptr, schema_len) = schema.pointer_length();
        let (table_ptr, table_len) = table.pointer_length();
        let (table_type_ptr, table_type_len) = table_type.pointer_length();
        // SAFETY: the statement handle is live and each non-null filter buffer
        // is readable for its length (or NUL-terminated for SQL_NTS).
        unsafe {
            (self.tables)(
                stmt,
                catalog_ptr,
                catalog_len,
                schema_ptr,
                schema_len,
                table_ptr,
                table_len,
                table_type_ptr,
                table_type_len,
            )
        }
    }

    fn columns(
        &self,
        stmt: SQLHSTMT,
        mut catalog: FilterArg,
        mut schema: FilterArg,
        mut table: FilterArg,
        mut column: FilterArg,
    ) -> SQLRETURN {
        let (catalog_ptr, catalog_len) = catalog.pointer_length();
        let (schema_ptr, schema_len) = schema.pointer_length();
        let (table_ptr, table_len) = table.pointer_length();
        let (column_ptr, column_len) = column.pointer_length();
        // SAFETY: the statement handle is live and each non-null filter buffer
        // is readable for its length (or NUL-terminated for SQL_NTS).
        unsafe {
            (self.columns)(
                stmt,
                catalog_ptr,
                catalog_len,
                schema_ptr,
                schema_len,
                table_ptr,
                table_len,
                column_ptr,
                column_len,
            )
        }
    }

    fn primary_keys(
        &self,
        stmt: SQLHSTMT,
        mut catalog: FilterArg,
        mut schema: FilterArg,
        mut table: FilterArg,
    ) -> SQLRETURN {
        let (catalog_ptr, catalog_len) = catalog.pointer_length();
        let (schema_ptr, schema_len) = schema.pointer_length();
        let (table_ptr, table_len) = table.pointer_length();
        // SAFETY: the statement handle is live and each non-null filter buffer
        // is readable for its length (or NUL-terminated for SQL_NTS).
        unsafe {
            (self.primary_keys)(
                stmt,
                catalog_ptr,
                catalog_len,
                schema_ptr,
                schema_len,
                table_ptr,
                table_len,
            )
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn foreign_keys(
        &self,
        stmt: SQLHSTMT,
        mut pk_catalog: FilterArg,
        mut pk_schema: FilterArg,
        mut pk_table: FilterArg,
        mut fk_catalog: FilterArg,
        mut fk_schema: FilterArg,
        mut fk_table: FilterArg,
    ) -> SQLRETURN {
        let (pk_catalog_ptr, pk_catalog_len) = pk_catalog.pointer_length();
        let (pk_schema_ptr, pk_schema_len) = pk_schema.pointer_length();
        let (pk_table_ptr, pk_table_len) = pk_table.pointer_length();
        let (fk_catalog_ptr, fk_catalog_len) = fk_catalog.pointer_length();
        let (fk_schema_ptr, fk_schema_len) = fk_schema.pointer_length();
        let (fk_table_ptr, fk_table_len) = fk_table.pointer_length();
        // SAFETY: the statement handle is live and each non-null filter buffer
        // is readable for its length (or NUL-terminated for SQL_NTS).
        unsafe {
            (self.foreign_keys)(
                stmt,
                pk_catalog_ptr,
                pk_catalog_len,
                pk_schema_ptr,
                pk_schema_len,
                pk_table_ptr,
                pk_table_len,
                fk_catalog_ptr,
                fk_catalog_len,
                fk_schema_ptr,
                fk_schema_len,
                fk_table_ptr,
                fk_table_len,
            )
        }
    }

    fn statistics(
        &self,
        stmt: SQLHSTMT,
        mut catalog: FilterArg,
        mut schema: FilterArg,
        mut table: FilterArg,
        unique: SQLUSMALLINT,
        reserved: SQLUSMALLINT,
    ) -> SQLRETURN {
        let (catalog_ptr, catalog_len) = catalog.pointer_length();
        let (schema_ptr, schema_len) = schema.pointer_length();
        let (table_ptr, table_len) = table.pointer_length();
        // SAFETY: the statement handle is live and each non-null filter buffer
        // is readable for its length (or NUL-terminated for SQL_NTS).
        unsafe {
            (self.statistics)(
                stmt,
                catalog_ptr,
                catalog_len,
                schema_ptr,
                schema_len,
                table_ptr,
                table_len,
                unique,
                reserved,
            )
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn special_columns(
        &self,
        stmt: SQLHSTMT,
        identifier_type: SQLSMALLINT,
        mut catalog: FilterArg,
        mut schema: FilterArg,
        mut table: FilterArg,
        scope: SQLSMALLINT,
        nullable: SQLSMALLINT,
    ) -> SQLRETURN {
        let (catalog_ptr, catalog_len) = catalog.pointer_length();
        let (schema_ptr, schema_len) = schema.pointer_length();
        let (table_ptr, table_len) = table.pointer_length();
        // SAFETY: the statement handle is live and each non-null filter buffer
        // is readable for its length (or NUL-terminated for SQL_NTS).
        unsafe {
            (self.special_columns)(
                stmt,
                identifier_type,
                catalog_ptr,
                catalog_len,
                schema_ptr,
                schema_len,
                table_ptr,
                table_len,
                scope,
                nullable,
            )
        }
    }

    fn procedures(
        &self,
        stmt: SQLHSTMT,
        mut catalog: FilterArg,
        mut schema: FilterArg,
        mut proc: FilterArg,
    ) -> SQLRETURN {
        let (catalog_ptr, catalog_len) = catalog.pointer_length();
        let (schema_ptr, schema_len) = schema.pointer_length();
        let (proc_ptr, proc_len) = proc.pointer_length();
        // SAFETY: the statement handle is live and each non-null filter buffer
        // is readable for its length (or NUL-terminated for SQL_NTS).
        unsafe {
            (self.procedures)(
                stmt,
                catalog_ptr,
                catalog_len,
                schema_ptr,
                schema_len,
                proc_ptr,
                proc_len,
            )
        }
    }

    fn procedure_columns(
        &self,
        stmt: SQLHSTMT,
        mut catalog: FilterArg,
        mut schema: FilterArg,
        mut proc: FilterArg,
        mut column: FilterArg,
    ) -> SQLRETURN {
        let (catalog_ptr, catalog_len) = catalog.pointer_length();
        let (schema_ptr, schema_len) = schema.pointer_length();
        let (proc_ptr, proc_len) = proc.pointer_length();
        let (column_ptr, column_len) = column.pointer_length();
        // SAFETY: the statement handle is live and each non-null filter buffer
        // is readable for its length (or NUL-terminated for SQL_NTS).
        unsafe {
            (self.procedure_columns)(
                stmt,
                catalog_ptr,
                catalog_len,
                schema_ptr,
                schema_len,
                proc_ptr,
                proc_len,
                column_ptr,
                column_len,
            )
        }
    }

    fn table_privileges(
        &self,
        stmt: SQLHSTMT,
        mut catalog: FilterArg,
        mut schema: FilterArg,
        mut table: FilterArg,
    ) -> SQLRETURN {
        let (catalog_ptr, catalog_len) = catalog.pointer_length();
        let (schema_ptr, schema_len) = schema.pointer_length();
        let (table_ptr, table_len) = table.pointer_length();
        // SAFETY: the statement handle is live and each non-null filter buffer
        // is readable for its length (or NUL-terminated for SQL_NTS).
        unsafe {
            (self.table_privileges)(
                stmt,
                catalog_ptr,
                catalog_len,
                schema_ptr,
                schema_len,
                table_ptr,
                table_len,
            )
        }
    }

    fn column_privileges(
        &self,
        stmt: SQLHSTMT,
        mut catalog: FilterArg,
        mut schema: FilterArg,
        mut table: FilterArg,
        mut column: FilterArg,
    ) -> SQLRETURN {
        let (catalog_ptr, catalog_len) = catalog.pointer_length();
        let (schema_ptr, schema_len) = schema.pointer_length();
        let (table_ptr, table_len) = table.pointer_length();
        let (column_ptr, column_len) = column.pointer_length();
        // SAFETY: the statement handle is live and each non-null filter buffer
        // is readable for its length (or NUL-terminated for SQL_NTS).
        unsafe {
            (self.column_privileges)(
                stmt,
                catalog_ptr,
                catalog_len,
                schema_ptr,
                schema_len,
                table_ptr,
                table_len,
                column_ptr,
                column_len,
            )
        }
    }

    fn get_info(
        &self,
        dbc: SQLHDBC,
        info_type: SQLUSMALLINT,
        buffer_length: SQLSMALLINT,
        null_value: bool,
    ) -> (SQLRETURN, Vec<u8>, SQLSMALLINT) {
        let mut buffer = info_buffer(info_type, buffer_length, null_value);
        let pointer = if null_value {
            std::ptr::null_mut()
        } else {
            buffer.as_mut_ptr().cast()
        };
        let mut length: SQLSMALLINT = 0;
        // SAFETY: the connection handle is live; the buffer is writable for the
        // InfoType's C width (or null) and the length pointer is valid.
        let return_code =
            unsafe { (self.get_info)(dbc, info_type, pointer, buffer_length, &mut length) };
        (return_code, buffer, length)
    }

    fn get_functions(
        &self,
        dbc: SQLHDBC,
        function_id: SQLUSMALLINT,
    ) -> (SQLRETURN, Vec<SQLUSMALLINT>) {
        let mut buffer = function_buffer(function_id);
        // SAFETY: the connection handle is live and the buffer is sized for the
        // selector's array (or one element for an individual id).
        let return_code = unsafe { (self.get_functions)(dbc, function_id, buffer.as_mut_ptr()) };
        (return_code, buffer)
    }

    fn get_data(
        &self,
        stmt: SQLHSTMT,
        column: SQLUSMALLINT,
        target_type: SQLSMALLINT,
        buffer_length: SQLLEN,
    ) -> (SQLRETURN, Option<String>, Option<SQLLEN>) {
        let length = usize::try_from(buffer_length).unwrap_or(0);
        let mut buffer = vec![0u8; length.max(1)];
        let pointer = buffer.as_mut_ptr().cast();
        let mut indicator: SQLLEN = 0;
        // SAFETY: the statement handle is live, the target buffer is writable
        // for `buffer_length` (or one byte at length 0), and the indicator
        // pointer is valid.
        let return_code = unsafe {
            (self.get_data)(
                stmt,
                column,
                target_type,
                pointer,
                buffer_length,
                &mut indicator,
            )
        };
        get_data_outcome(return_code, indicator, &buffer)
    }

    fn get_data_bytes(
        &self,
        stmt: SQLHSTMT,
        column: SQLUSMALLINT,
        target_type: SQLSMALLINT,
        buffer_length: SQLLEN,
        null_indicator: bool,
    ) -> (SQLRETURN, SQLLEN, Vec<u8>) {
        let mut buffer = target_buffer(target_type, buffer_length);
        let pointer = if buffer.is_empty() {
            std::ptr::null_mut()
        } else {
            buffer.as_mut_ptr().cast()
        };
        let mut indicator: SQLLEN = 0;
        let indicator_ptr: *mut SQLLEN = if null_indicator {
            std::ptr::null_mut()
        } else {
            &mut indicator
        };
        // SAFETY: the statement handle is live, the target buffer is writable
        // for the C target's size, and a non-null indicator pointer is valid.
        let return_code = unsafe {
            (self.get_data)(
                stmt,
                column,
                target_type,
                pointer,
                buffer_length,
                indicator_ptr,
            )
        };
        (return_code, indicator, buffer)
    }

    fn free_stmt(&self, stmt: SQLHSTMT, option: SQLUSMALLINT) -> SQLRETURN {
        // SAFETY: the statement handle is live.
        let return_code = unsafe { (self.free_stmt)(stmt, option) };
        if success(return_code) && (option == SQL_UNBIND || option == SQL_DROP) {
            self.bound.remove_statement(stmt);
            self.rowset.remove_statement(stmt);
        }
        return_code
    }

    fn close_cursor(&self, stmt: SQLHSTMT) -> SQLRETURN {
        // SAFETY: the statement handle is live.
        unsafe { (self.close_cursor)(stmt) }
    }

    fn set_cursor_name(
        &self,
        stmt: SQLHSTMT,
        name: Option<&mut [u8]>,
        name_length: SQLSMALLINT,
    ) -> SQLRETURN {
        let pointer = name.map_or(std::ptr::null_mut(), |bytes| bytes.as_mut_ptr());
        // SAFETY: the statement handle is live and the name buffer (when
        // present) is readable for the supplied length or NUL-terminated.
        unsafe { (self.set_cursor_name)(stmt, pointer, name_length) }
    }

    fn set_cursor_name_w(
        &self,
        stmt: SQLHSTMT,
        name: Option<&mut [u16]>,
        name_length: SQLSMALLINT,
    ) -> SQLRETURN {
        let pointer = name.map_or(std::ptr::null_mut(), |units| units.as_mut_ptr());
        // SAFETY: the statement handle is live and the name buffer (when
        // present) is readable for the supplied unit count or NUL-terminated.
        unsafe { (self.set_cursor_name_w)(stmt, pointer, name_length) }
    }

    fn get_cursor_name(
        &self,
        stmt: SQLHSTMT,
        buffer_length: SQLSMALLINT,
        null_name: bool,
    ) -> (SQLRETURN, Option<String>, SQLSMALLINT) {
        get_cursor_name_with(buffer_length, null_name, |pointer, length, name_length| {
            // SAFETY: the statement handle is live, the name buffer is writable
            // for `buffer_length` (or null when requested), and the output
            // pointer is valid.
            unsafe { (self.get_cursor_name)(stmt, pointer, length, name_length) }
        })
    }

    fn get_cursor_name_w(
        &self,
        stmt: SQLHSTMT,
        buffer_length: SQLSMALLINT,
        null_name: bool,
    ) -> (SQLRETURN, Option<String>, SQLSMALLINT) {
        get_cursor_name_w_with(buffer_length, null_name, |pointer, length, name_length| {
            // SAFETY: the statement handle is live, the name buffer is writable
            // for `buffer_length` units (or null when requested), and the
            // output pointer is valid.
            unsafe { (self.get_cursor_name_w)(stmt, pointer, length, name_length) }
        })
    }

    fn native_sql(
        &self,
        dbc: SQLHDBC,
        text: Option<&mut [u8]>,
        text_length: SQLINTEGER,
        buffer_length: SQLINTEGER,
        null_output: bool,
    ) -> (SQLRETURN, Option<String>, SQLINTEGER) {
        native_sql_with(
            text,
            text_length,
            buffer_length,
            null_output,
            |input, in_length, output, out_length, text_length_2| {
                // SAFETY: the connection handle is live, the input buffer is
                // readable for `in_length` (or NUL-terminated), the output
                // buffer is writable for `out_length` when non-null, and the
                // length pointer is valid.
                unsafe {
                    (self.native_sql)(dbc, input, in_length, output, out_length, text_length_2)
                }
            },
        )
    }

    fn native_sql_w(
        &self,
        dbc: SQLHDBC,
        text: Option<&mut [u16]>,
        text_length: SQLINTEGER,
        buffer_length: SQLINTEGER,
        null_output: bool,
    ) -> (SQLRETURN, Option<String>, SQLINTEGER) {
        native_sql_w_with(
            text,
            text_length,
            buffer_length,
            null_output,
            |input, in_length, output, out_length, text_length_2| {
                // SAFETY: the connection handle is live, the input buffer is
                // readable for `in_length` (or NUL-terminated), the output
                // buffer is writable for `out_length` when non-null, and the
                // length pointer is valid.
                unsafe {
                    (self.native_sql_w)(dbc, input, in_length, output, out_length, text_length_2)
                }
            },
        )
    }

    fn free_handle(&self, handle_type: SQLSMALLINT, handle: SQLHANDLE) -> SQLRETURN {
        // SAFETY: the handle is live.
        let return_code = unsafe { (self.free)(handle_type, handle) };
        if handle_type == SQL_HANDLE_STMT && success(return_code) {
            self.bound.remove_statement(handle);
            self.rowset.remove_statement(handle);
        }
        return_code
    }

    fn cancel_handle(&self, handle_type: SQLSMALLINT, handle: SQLHANDLE) -> SQLRETURN {
        // SAFETY: the handle is live.
        unsafe { (self.cancel_handle)(handle_type, handle) }
    }

    fn cancel(&self, statement: SQLHANDLE) -> SQLRETURN {
        // SAFETY: the handle is live.
        unsafe { (self.cancel)(statement) }
    }

    fn complete_async(
        &self,
        handle_type: SQLSMALLINT,
        handle: SQLHANDLE,
        async_ret_code: Option<&mut SQLRETURN>,
    ) -> SQLRETURN {
        let pointer = async_ret_code.map_or(std::ptr::null_mut(), |code| code as *mut SQLRETURN);
        // SAFETY: the handle is live and the optional output cell is writable.
        unsafe { (self.complete_async)(handle_type, handle, pointer) }
    }

    fn diagnostics(&self, handle_type: SQLSMALLINT, handle: SQLHANDLE) -> String {
        let mut state = [0u8; 6];
        let mut native_error: SQLINTEGER = 0;
        let mut message = [0u8; DIAG_MESSAGE_LENGTH];
        let mut length: SQLSMALLINT = 0;

        // SAFETY: buffers are sized for the call.
        let return_code = unsafe {
            (self.get_diag_rec)(
                handle_type,
                handle,
                1,
                state.as_mut_ptr(),
                &mut native_error,
                message.as_mut_ptr(),
                message.len() as SQLSMALLINT,
                &mut length,
            )
        };
        if return_code != SQL_SUCCESS && return_code != SQL_SUCCESS_WITH_INFO {
            return format!("no diagnostic record (SQLGetDiagRec returned {return_code})");
        }
        let length = usize::try_from(length).unwrap_or(0).min(message.len());
        format!(
            "{}: {}",
            String::from_utf8_lossy(&state[..5]),
            String::from_utf8_lossy(&message[..length])
        )
    }

    fn get_diag_rec(
        &self,
        handle_type: SQLSMALLINT,
        handle: SQLHANDLE,
        record: SQLSMALLINT,
    ) -> (SQLRETURN, Option<String>) {
        let mut state = [0u8; 6];
        let mut native_error: SQLINTEGER = 0;
        let mut message = [0u8; DIAG_MESSAGE_LENGTH];
        let mut length: SQLSMALLINT = 0;

        // SAFETY: buffers are sized for the call.
        let return_code = unsafe {
            (self.get_diag_rec)(
                handle_type,
                handle,
                record,
                state.as_mut_ptr(),
                &mut native_error,
                message.as_mut_ptr(),
                message.len() as SQLSMALLINT,
                &mut length,
            )
        };
        let sql_state = (return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO)
            .then(|| String::from_utf8_lossy(&state[..5]).into_owned());
        (return_code, sql_state)
    }

    fn get_diag_field(&self, handle_type: SQLSMALLINT, handle: SQLHANDLE) -> (SQLRETURN, i32) {
        let mut count: SQLINTEGER = 0;
        let mut length: SQLSMALLINT = 0;
        // SAFETY: the buffer is sized for a SQLINTEGER diagnostic field.
        let return_code = unsafe {
            (self.get_diag_field)(
                handle_type,
                handle,
                0,
                SQL_DIAG_NUMBER,
                &mut count as *mut SQLINTEGER as SQLPOINTER,
                std::mem::size_of::<SQLINTEGER>() as SQLSMALLINT,
                &mut length,
            )
        };
        (return_code, count)
    }

    fn get_diag_cursor_row_count(
        &self,
        handle_type: SQLSMALLINT,
        handle: SQLHANDLE,
    ) -> (SQLRETURN, SQLLEN) {
        let mut count: SQLLEN = 0;
        let mut length: SQLSMALLINT = 0;
        // SAFETY: the buffer is sized for the SQLLEN diagnostic field.
        let return_code = unsafe {
            (self.get_diag_field)(
                handle_type,
                handle,
                0,
                SQL_DIAG_CURSOR_ROW_COUNT,
                &mut count as *mut SQLLEN as SQLPOINTER,
                std::mem::size_of::<SQLLEN>() as SQLSMALLINT,
                &mut length,
            )
        };
        (return_code, count)
    }
}
