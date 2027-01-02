//! Shared symbols, constants, and fixtures for the ABI tests.
//!
//! Proves the real C ABI: loads `flex_odbc.dll` the way an ODBC Driver Manager
//! would and calls the exported symbols through their function pointers.
//!
//! Build the driver and the mock sidecar first (`scripts/test.ps1` does both).
//! Override the DLL location with `FLEX_ODBC_DLL`.

#![allow(dead_code)]
#![allow(unused_imports)]
// ABI test helpers are test-only; clippy's test allowances do not cover
// helper functions outside `#[test]`, and the DLL calls are raw C ABI.
#![allow(clippy::expect_used, clippy::panic, clippy::undocumented_unsafe_blocks)]
#![allow(clippy::too_many_lines)]
// This shared test module is included as a private child of each ABI test
// crate; its `pub` items are the parent test's view of the helpers, not a
// published API.
#![allow(unreachable_pub)]

pub use std::collections::BTreeMap;
pub use std::ffi::c_void;
pub use std::path::{Path, PathBuf};
pub use std::time::{Duration, Instant};

pub use flex_odbc_test_support::{
    DllTrustRootsGuard, DriverConfigFixture, DriverKey, EnvGuard, GrpcForwarder,
};
pub use libloading::{Library, Symbol};

pub type SqlReturn = i16;
pub type SqlHandle = *mut c_void;

pub type AllocHandleFn = unsafe extern "system" fn(i16, SqlHandle, *mut SqlHandle) -> SqlReturn;
pub type FreeHandleFn = unsafe extern "system" fn(i16, SqlHandle) -> SqlReturn;
pub type SetEnvAttrFn = unsafe extern "system" fn(SqlHandle, i32, *mut c_void, i32) -> SqlReturn;
pub type GetDiagRecFn = unsafe extern "system" fn(
    i16,
    SqlHandle,
    i16,
    *mut u8,
    *mut i32,
    *mut u8,
    i16,
    *mut i16,
) -> SqlReturn;
pub type GetDiagRecWFn = unsafe extern "system" fn(
    i16,
    SqlHandle,
    i16,
    *mut u16,
    *mut i32,
    *mut u16,
    i16,
    *mut i16,
) -> SqlReturn;
pub type GetDiagFieldFn =
    unsafe extern "system" fn(i16, SqlHandle, i16, i16, *mut c_void, i16, *mut i16) -> SqlReturn;
pub type DriverConnectFn = unsafe extern "system" fn(
    SqlHandle,
    SqlHandle,
    *mut u8,
    i16,
    *mut u8,
    i16,
    *mut i16,
    u16,
) -> SqlReturn;
pub type DriverConnectWFn = unsafe extern "system" fn(
    SqlHandle,
    SqlHandle,
    *mut u16,
    i16,
    *mut u16,
    i16,
    *mut i16,
    u16,
) -> SqlReturn;
pub type ConnectFn =
    unsafe extern "system" fn(SqlHandle, *mut u8, i16, *mut u8, i16, *mut u8, i16) -> SqlReturn;
pub type ConnectWFn =
    unsafe extern "system" fn(SqlHandle, *mut u16, i16, *mut u16, i16, *mut u16, i16) -> SqlReturn;
pub type DisconnectFn = unsafe extern "system" fn(SqlHandle) -> SqlReturn;
pub type PrepareFn = unsafe extern "system" fn(SqlHandle, *mut u8, i32) -> SqlReturn;
pub type PrepareWFn = unsafe extern "system" fn(SqlHandle, *mut u16, i32) -> SqlReturn;
pub type ExecDirectFn = unsafe extern "system" fn(SqlHandle, *mut u8, i32) -> SqlReturn;
pub type ExecDirectWFn = unsafe extern "system" fn(SqlHandle, *mut u16, i32) -> SqlReturn;
pub type ExecuteFn = unsafe extern "system" fn(SqlHandle) -> SqlReturn;
pub type ParamDataFn = unsafe extern "system" fn(SqlHandle, *mut *mut c_void) -> SqlReturn;
pub type PutDataFn = unsafe extern "system" fn(SqlHandle, *mut c_void, isize) -> SqlReturn;
pub type FetchFn = unsafe extern "system" fn(SqlHandle) -> SqlReturn;
pub type MoreResultsFn = unsafe extern "system" fn(SqlHandle) -> SqlReturn;
pub type NumResultColsFn = unsafe extern "system" fn(SqlHandle, *mut i16) -> SqlReturn;
pub type DescribeColFn = unsafe extern "system" fn(
    SqlHandle,
    u16,
    *mut u8,
    i16,
    *mut i16,
    *mut i16,
    *mut usize,
    *mut i16,
    *mut i16,
) -> SqlReturn;
pub type DescribeColWFn = unsafe extern "system" fn(
    SqlHandle,
    u16,
    *mut u16,
    i16,
    *mut i16,
    *mut i16,
    *mut usize,
    *mut i16,
    *mut i16,
) -> SqlReturn;
pub type ColAttributeFn = unsafe extern "system" fn(
    SqlHandle,
    u16,
    u16,
    *mut c_void,
    i16,
    *mut i16,
    *mut isize,
) -> SqlReturn;
pub type GetDataFn =
    unsafe extern "system" fn(SqlHandle, u16, i16, *mut c_void, isize, *mut isize) -> SqlReturn;
pub type GetDescFieldFn =
    unsafe extern "system" fn(SqlHandle, i16, u16, *mut c_void, i32, *mut i32) -> SqlReturn;
pub type GetDescFieldWFn =
    unsafe extern "system" fn(SqlHandle, i16, u16, *mut c_void, i32, *mut i32) -> SqlReturn;
pub type GetDescRecFn = unsafe extern "system" fn(
    SqlHandle,
    i16,
    *mut u8,
    i16,
    *mut i16,
    *mut i16,
    *mut i16,
    *mut isize,
    *mut i16,
    *mut i16,
    *mut i16,
) -> SqlReturn;
pub type GetDescRecWFn = unsafe extern "system" fn(
    SqlHandle,
    i16,
    *mut u16,
    i16,
    *mut i16,
    *mut i16,
    *mut i16,
    *mut isize,
    *mut i16,
    *mut i16,
    *mut i16,
) -> SqlReturn;
pub type SetDescFieldFn =
    unsafe extern "system" fn(SqlHandle, i16, u16, *mut c_void, i32) -> SqlReturn;
pub type SetDescRecFn = unsafe extern "system" fn(
    SqlHandle,
    i16,
    i16,
    i16,
    isize,
    i16,
    i16,
    *mut c_void,
    *mut isize,
    *mut isize,
) -> SqlReturn;
pub type SetDescFieldWFn =
    unsafe extern "system" fn(SqlHandle, i16, u16, *mut c_void, i32) -> SqlReturn;
pub type CopyDescFn = unsafe extern "system" fn(SqlHandle, SqlHandle) -> SqlReturn;
pub type BindColFn =
    unsafe extern "system" fn(SqlHandle, u16, i16, *mut c_void, isize, *mut isize) -> SqlReturn;
pub type BindParameterFn = unsafe extern "system" fn(
    SqlHandle,
    u16,
    i16,
    i16,
    i16,
    usize,
    i16,
    *mut c_void,
    isize,
    *mut isize,
) -> SqlReturn;
pub type NumParamsFn = unsafe extern "system" fn(SqlHandle, *mut i16) -> SqlReturn;
pub type DescribeParamFn = unsafe extern "system" fn(
    SqlHandle,
    u16,
    *mut i16,
    *mut usize,
    *mut i16,
    *mut i16,
) -> SqlReturn;
pub type FreeStmtFn = unsafe extern "system" fn(SqlHandle, u16) -> SqlReturn;
pub type CloseCursorFn = unsafe extern "system" fn(SqlHandle) -> SqlReturn;
pub type FetchScrollFn = unsafe extern "system" fn(SqlHandle, i16, isize) -> SqlReturn;
pub type SetPosFn = unsafe extern "system" fn(SqlHandle, usize, u16, u16) -> SqlReturn;
pub type ExtendedFetchFn =
    unsafe extern "system" fn(SqlHandle, u16, isize, *mut usize, *mut u16) -> SqlReturn;
pub type SetCursorNameFn = unsafe extern "system" fn(SqlHandle, *mut u8, i16) -> SqlReturn;
pub type SetCursorNameWFn = unsafe extern "system" fn(SqlHandle, *mut u16, i16) -> SqlReturn;
pub type GetCursorNameFn =
    unsafe extern "system" fn(SqlHandle, *mut u8, i16, *mut i16) -> SqlReturn;
pub type GetCursorNameWFn =
    unsafe extern "system" fn(SqlHandle, *mut u16, i16, *mut i16) -> SqlReturn;
pub type NativeSqlFn =
    unsafe extern "system" fn(SqlHandle, *mut u8, i32, *mut u8, i32, *mut i32) -> SqlReturn;
pub type NativeSqlWFn =
    unsafe extern "system" fn(SqlHandle, *mut u16, i32, *mut u16, i32, *mut i32) -> SqlReturn;
pub type CancelFn = unsafe extern "system" fn(SqlHandle) -> SqlReturn;
pub type CancelHandleFn = unsafe extern "system" fn(i16, SqlHandle) -> SqlReturn;
pub type CompleteAsyncFn = unsafe extern "system" fn(i16, SqlHandle, *mut SqlReturn) -> SqlReturn;
pub type SetAttrFn = unsafe extern "system" fn(SqlHandle, i32, *mut c_void, i32) -> SqlReturn;
pub type GetAttrFn =
    unsafe extern "system" fn(SqlHandle, i32, *mut c_void, i32, *mut i32) -> SqlReturn;
pub type RowCountFn = unsafe extern "system" fn(SqlHandle, *mut isize) -> SqlReturn;
pub type GetInfoFn =
    unsafe extern "system" fn(SqlHandle, u16, *mut c_void, i16, *mut i16) -> SqlReturn;
pub type GetFunctionsFn = unsafe extern "system" fn(SqlHandle, u16, *mut u16) -> SqlReturn;
pub type EndTranFn = unsafe extern "system" fn(i16, SqlHandle, i16) -> SqlReturn;
pub type GetTypeInfoFn = unsafe extern "system" fn(SqlHandle, i16) -> SqlReturn;
pub type GetTypeInfoWFn = unsafe extern "system" fn(SqlHandle, i16) -> SqlReturn;
pub type TablesFn = unsafe extern "system" fn(
    SqlHandle,
    *mut u8,
    i16,
    *mut u8,
    i16,
    *mut u8,
    i16,
    *mut u8,
    i16,
) -> SqlReturn;
pub type TablesWFn = unsafe extern "system" fn(
    SqlHandle,
    *mut u16,
    i16,
    *mut u16,
    i16,
    *mut u16,
    i16,
    *mut u16,
    i16,
) -> SqlReturn;
pub type ColumnsFn = unsafe extern "system" fn(
    SqlHandle,
    *mut u8,
    i16,
    *mut u8,
    i16,
    *mut u8,
    i16,
    *mut u8,
    i16,
) -> SqlReturn;
pub type ColumnsWFn = unsafe extern "system" fn(
    SqlHandle,
    *mut u16,
    i16,
    *mut u16,
    i16,
    *mut u16,
    i16,
    *mut u16,
    i16,
) -> SqlReturn;
pub type PrimaryKeysFn =
    unsafe extern "system" fn(SqlHandle, *mut u8, i16, *mut u8, i16, *mut u8, i16) -> SqlReturn;
pub type PrimaryKeysWFn =
    unsafe extern "system" fn(SqlHandle, *mut u16, i16, *mut u16, i16, *mut u16, i16) -> SqlReturn;
pub type StatisticsFn = unsafe extern "system" fn(
    SqlHandle,
    *mut u8,
    i16,
    *mut u8,
    i16,
    *mut u8,
    i16,
    u16,
    u16,
) -> SqlReturn;
pub type SpecialColumnsFn = unsafe extern "system" fn(
    SqlHandle,
    i16,
    *mut u8,
    i16,
    *mut u8,
    i16,
    *mut u8,
    i16,
    i16,
    i16,
) -> SqlReturn;
pub type SpecialColumnsWFn = unsafe extern "system" fn(
    SqlHandle,
    i16,
    *mut u16,
    i16,
    *mut u16,
    i16,
    *mut u16,
    i16,
    i16,
    i16,
) -> SqlReturn;
pub type ProceduresFn =
    unsafe extern "system" fn(SqlHandle, *mut u8, i16, *mut u8, i16, *mut u8, i16) -> SqlReturn;
pub type TablePrivilegesFn =
    unsafe extern "system" fn(SqlHandle, *mut u8, i16, *mut u8, i16, *mut u8, i16) -> SqlReturn;
pub type ColumnPrivilegesFn = unsafe extern "system" fn(
    SqlHandle,
    *mut u8,
    i16,
    *mut u8,
    i16,
    *mut u8,
    i16,
    *mut u8,
    i16,
) -> SqlReturn;
pub type ColumnPrivilegesWFn = unsafe extern "system" fn(
    SqlHandle,
    *mut u16,
    i16,
    *mut u16,
    i16,
    *mut u16,
    i16,
    *mut u16,
    i16,
) -> SqlReturn;
pub type TablePrivilegesWFn =
    unsafe extern "system" fn(SqlHandle, *mut u16, i16, *mut u16, i16, *mut u16, i16) -> SqlReturn;
pub type ProceduresWFn =
    unsafe extern "system" fn(SqlHandle, *mut u16, i16, *mut u16, i16, *mut u16, i16) -> SqlReturn;
pub type ProcedureColumnsFn = unsafe extern "system" fn(
    SqlHandle,
    *mut u8,
    i16,
    *mut u8,
    i16,
    *mut u8,
    i16,
    *mut u8,
    i16,
) -> SqlReturn;
pub type ProcedureColumnsWFn = unsafe extern "system" fn(
    SqlHandle,
    *mut u16,
    i16,
    *mut u16,
    i16,
    *mut u16,
    i16,
    *mut u16,
    i16,
) -> SqlReturn;
pub type StatisticsWFn = unsafe extern "system" fn(
    SqlHandle,
    *mut u16,
    i16,
    *mut u16,
    i16,
    *mut u16,
    i16,
    u16,
    u16,
) -> SqlReturn;
pub type ForeignKeysFn = unsafe extern "system" fn(
    SqlHandle,
    *mut u8,
    i16,
    *mut u8,
    i16,
    *mut u8,
    i16,
    *mut u8,
    i16,
    *mut u8,
    i16,
    *mut u8,
    i16,
) -> SqlReturn;
pub type ForeignKeysWFn = unsafe extern "system" fn(
    SqlHandle,
    *mut u16,
    i16,
    *mut u16,
    i16,
    *mut u16,
    i16,
    *mut u16,
    i16,
    *mut u16,
    i16,
    *mut u16,
    i16,
) -> SqlReturn;

pub const SQL_HANDLE_ENV: i16 = 1;
pub const SQL_HANDLE_DBC: i16 = 2;
pub const SQL_HANDLE_STMT: i16 = 3;
pub const SQL_HANDLE_DESC: i16 = 4;
pub const SQL_ATTR_ODBC_VERSION: i32 = 200;
pub const SQL_ATTR_OUTPUT_NTS: i32 = 10001;
pub const SQL_ATTR_CONNECTION_POOLING: i32 = 201;
pub const SQL_ATTR_CP_MATCH: i32 = 202;
/// The defined `SQL_ATTR_CP_MATCH` values; the driver rejects both with
/// `HYC00`.
pub const SQL_CP_STRICT_MATCH: usize = 0;
pub const SQL_CP_RELAXED_MATCH: usize = 1;
pub const SQL_ATTR_MAX_ROWS: i32 = 1;
pub const SQL_ATTR_NOSCAN: i32 = 2;
pub const SQL_ATTR_MAX_LENGTH: i32 = 3;
pub const SQL_ATTR_ASYNC_ENABLE: i32 = 4;
pub const SQL_ATTR_KEYSET_SIZE: i32 = 8;
pub const SQL_ATTR_USE_BOOKMARKS: i32 = 12;
pub const SQL_ATTR_ENABLE_AUTO_IPD: i32 = 15;
pub const SQL_NOSCAN_ON: usize = 1;
pub const SQL_ASYNC_ENABLE_OFF: usize = 0;
pub const SQL_ASYNC_ENABLE_ON: usize = 1;
pub const SQL_ASYNC_MODE: u16 = 10021;
pub const SQL_AM_STATEMENT: u32 = 2;
pub const SQL_API_SQLCOMPLETEASYNC: u16 = 1551;
pub const SQL_UB_ON: usize = 1;
pub const SQL_ATTR_ROW_NUMBER: i32 = 14;
pub const SQL_ATTR_ACCESS_MODE: i32 = 101;
pub const SQL_ATTR_AUTOCOMMIT: i32 = 102;
pub const SQL_AUTOCOMMIT_OFF: usize = 0;
pub const SQL_AUTOCOMMIT_ON: usize = 1;
pub const SQL_ATTR_LOGIN_TIMEOUT: i32 = 103;
pub const SQL_ATTR_TXN_ISOLATION: i32 = 108;
pub const SQL_TXN_READ_COMMITTED: usize = 2;
pub const SQL_TXN_SERIALIZABLE: usize = 8;
pub const SQL_ATTR_CURRENT_CATALOG: i32 = 109;
pub const SQL_ATTR_QUIET_MODE: i32 = 111;
pub const SQL_ATTR_PACKET_SIZE: i32 = 112;
pub const SQL_ATTR_CONNECTION_TIMEOUT: i32 = 113;
pub const SQL_ATTR_CONNECTION_DEAD: i32 = 1209;
pub const SQL_ATTR_AUTO_IPD: i32 = 10001;
pub const SQL_ATTR_METADATA_ID: i32 = 10014;
pub const SQL_ATTR_QUERY_TIMEOUT: i32 = 0;
pub const SQL_ATTR_CURSOR_TYPE: i32 = 6;
pub const SQL_CURSOR_FORWARD_ONLY: usize = 0;
pub const SQL_CURSOR_STATIC: usize = 3;
pub const SQL_FETCH_NEXT: i16 = 1;
pub const SQL_FETCH_FIRST: i16 = 2;
pub const SQL_FETCH_LAST: i16 = 3;
pub const SQL_FETCH_PRIOR: i16 = 4;
pub const SQL_FETCH_ABSOLUTE: i16 = 5;
pub const SQL_ATTR_CONCURRENCY: i32 = 7;
pub const SQL_CONCUR_READ_ONLY: usize = 1;
pub const SQL_CONCUR_LOCK: usize = 2;
pub const SQL_CONCUR_ROWVER: usize = 3;
pub const SQL_CONCUR_VALUES: usize = 4;
pub const SQL_ATTR_ROW_BIND_TYPE: i32 = 5;
pub const SQL_ATTR_ROW_BIND_OFFSET_PTR: i32 = 23;
pub const SQL_ATTR_ROW_ARRAY_SIZE: i32 = 27;
pub const SQL_ROWSET_SIZE: i32 = 9;
pub const SQL_ATTR_ROW_STATUS_PTR: i32 = 25;
pub const SQL_ATTR_ROWS_FETCHED_PTR: i32 = 26;
pub const SQL_ROW_SUCCESS: u16 = 0;
pub const SQL_ROW_DELETED: u16 = 1;
pub const SQL_ROW_UPDATED: u16 = 2;
pub const SQL_ROW_ADDED: u16 = 4;
pub const SQL_ROW_SUCCESS_WITH_INFO: u16 = 6;
pub const SQL_ROW_ERROR: u16 = 5;
pub const SQL_ROW_NOROW: u16 = 3;
pub const SQL_POSITION: u16 = 0;
pub const SQL_REFRESH: u16 = 1;
pub const SQL_UPDATE: u16 = 2;
pub const SQL_DELETE: u16 = 3;
pub const SQL_LOCK_NO_CHANGE: u16 = 0;
pub const SQL_LOCK_EXCLUSIVE: u16 = 1;
pub const SQL_LOCK_UNLOCK: u16 = 2;
pub const SQL_ATTR_APP_ROW_DESC: i32 = 10010;
pub const SQL_ATTR_APP_PARAM_DESC: i32 = 10011;
pub const SQL_ATTR_IMP_ROW_DESC: i32 = 10012;
pub const SQL_ATTR_IMP_PARAM_DESC: i32 = 10013;
pub const SQL_DIAG_RETURNCODE: i16 = 1;
pub const SQL_DIAG_NUMBER: i16 = 2;
pub const SQL_DIAG_ROW_COUNT: i16 = 3;
pub const SQL_DIAG_SQLSTATE: i16 = 4;
pub const SQL_DIAG_NATIVE: i16 = 5;
pub const SQL_DIAG_MESSAGE_TEXT: i16 = 6;
pub const SQL_DIAG_DYNAMIC_FUNCTION: i16 = 7;
pub const SQL_DIAG_CLASS_ORIGIN: i16 = 8;
pub const SQL_DIAG_SUBCLASS_ORIGIN: i16 = 9;
pub const SQL_DIAG_CONNECTION_NAME: i16 = 10;
pub const SQL_DIAG_SERVER_NAME: i16 = 11;
pub const SQL_DIAG_DYNAMIC_FUNCTION_CODE: i16 = 12;
pub const SQL_DIAG_COLUMN_NUMBER: i16 = -1247;
pub const SQL_DIAG_ROW_NUMBER: i16 = -1248;
pub const SQL_DIAG_CURSOR_ROW_COUNT: i16 = -1249;
pub const SQL_DIAG_UNKNOWN_STATEMENT: i32 = 0;
pub const SQL_DATA_SOURCE_NAME: u16 = 2;
pub const SQL_MODE_READ_ONLY: usize = 1;
pub const SQL_METADATA_ID_ON: usize = 1;
pub const SQL_C_CHAR: i16 = 1;
pub const SQL_C_NUMERIC: i16 = 2;
pub const SQL_C_WCHAR: i16 = -8;
pub const SQL_C_BIT: i16 = -7;
pub const SQL_C_SLONG: i16 = -16;
pub const SQL_C_STINYINT: i16 = -26;
pub const SQL_INTEGER: i16 = 4;
pub const SQL_GETDATA_EXTENSIONS: u16 = 81;
pub const SQL_CURSOR_COMMIT_BEHAVIOR: u16 = 23;
pub const SQL_CURSOR_ROLLBACK_BEHAVIOR: u16 = 24;
pub const SQL_DEFAULT_TXN_ISOLATION: u16 = 26;
pub const SQL_TXN_CAPABLE: u16 = 46;
pub const SQL_TXN_ISOLATION_OPTION: u16 = 72;
pub const SQL_SQL_CONFORMANCE: u16 = 118;
pub const SQL_TC_NONE: u16 = 0;
pub const SQL_TC_DML: u16 = 1;
pub const SQL_SC_SQL92_ENTRY: u32 = 1;
pub const SQL_CB_PRESERVE: u16 = 2;
pub const SQL_C_DOUBLE: i16 = 8;
pub const SQL_C_TYPE_DATE: i16 = 91;
pub const SQL_C_TYPE_TIME: i16 = 92;
pub const SQL_C_TYPE_TIMESTAMP: i16 = 93;
pub const SQL_C_DATE: i16 = 9;
pub const SQL_C_TIME: i16 = 10;
pub const SQL_C_TIMESTAMP: i16 = 11;
pub const SQL_TYPE_DATE: i16 = 91;
pub const SQL_TYPE_TIME: i16 = 92;
pub const SQL_TYPE_TIMESTAMP: i16 = 93;
pub const SQL_DATE: i16 = 9;
pub const SQL_TIME: i16 = 10;
pub const SQL_TIMESTAMP: i16 = 11;
pub const SQL_CODE_DATE: i16 = 1;
pub const SQL_CODE_TIME: i16 = 2;
pub const SQL_CODE_TIMESTAMP: i16 = 3;
pub const SQL_C_DEFAULT: i16 = 99;
pub const SQL_C_BINARY: i16 = -2;
pub const SQL_C_GUID: i16 = -11;
pub const SQL_C_INTERVAL_YEAR: i16 = 101;
pub const SQL_DATETIME: i16 = 9;
pub const SQL_INTERVAL: i16 = 10;
pub const SQL_NULL_DATA: isize = -1;
pub const SQL_DATA_AT_EXEC: isize = -2;
pub const SQL_NTS_LEN: i16 = -3;
pub const SQL_NEED_DATA: i16 = 99;
pub const SQL_STILL_EXECUTING: i16 = 2;
pub const SQL_PARAM_INPUT: i16 = 1;
pub const SQL_VARCHAR: i16 = 12;
pub const SQL_DRIVER_NOPROMPT: u16 = 0;
pub const SQL_SUCCESS_WITH_INFO: i16 = 1;
pub const SQL_CLOSE: u16 = 0;
pub const SQL_DROP: u16 = 1;
pub const SQL_UNBIND: u16 = 2;
pub const SQL_RESET_PARAMS: u16 = 3;
pub const SQL_SUCCESS: i16 = 0;
pub const SQL_NO_DATA: i16 = 100;
pub const SQL_ERROR: i16 = -1;
pub const SQL_INVALID_HANDLE: i16 = -2;
pub const SQL_COMMIT: i16 = 0;
pub const SQL_ROLLBACK: i16 = 1;
pub const SQL_INDEX_UNIQUE: u16 = 0;
pub const SQL_INDEX_ALL: u16 = 1;
pub const SQL_QUICK: u16 = 0;
pub const SQL_ENSURE: u16 = 1;
pub const SQL_BEST_ROWID: i16 = 1;
pub const SQL_ROWVER: i16 = 2;
pub const SQL_SCOPE_CURROW: i16 = 0;
pub const SQL_SCOPE_TRANSACTION: i16 = 1;
pub const SQL_SCOPE_SESSION: i16 = 2;
pub const SQL_NO_NULLS: i16 = 0;
pub const SQL_NULLABLE: i16 = 1;

pub const SQL_DESC_CONCISE_TYPE: u16 = 2;
pub const SQL_DESC_DATETIME_INTERVAL_CODE: u16 = 1007;
pub const SQL_DESC_COUNT: u16 = 1001;
pub const SQL_DESC_NAME: u16 = 1011;
pub const SQL_DESC_TYPE: u16 = 1002;
pub const SQL_DESC_TABLE_NAME: u16 = 15;
pub const SQL_DESC_SCHEMA_NAME: u16 = 16;
pub const SQL_DESC_CATALOG_NAME: u16 = 17;
pub const SQL_DESC_LABEL: u16 = 18;
pub const SQL_DESC_TYPE_NAME: u16 = 14;
pub const SQL_DESC_BASE_COLUMN_NAME: u16 = 22;
pub const SQL_DESC_BASE_TABLE_NAME: u16 = 23;
pub const SQL_DESC_LITERAL_PREFIX: u16 = 27;
pub const SQL_DESC_LITERAL_SUFFIX: u16 = 28;
pub const SQL_DESC_LOCAL_TYPE_NAME: u16 = 29;
pub const SQL_DESC_PRECISION: u16 = 1005;
pub const SQL_COLUMN_PRECISION: u16 = 4;
pub const SQL_DESC_SCALE: u16 = 1006;
pub const SQL_COLUMN_SCALE: u16 = 5;
pub const SQL_DESC_LENGTH: u16 = 1003;
pub const SQL_COLUMN_LENGTH: u16 = 3;
pub const SQL_DESC_OCTET_LENGTH: u16 = 1013;
pub const SQL_DESC_DISPLAY_SIZE: u16 = 6;
pub const SQL_DESC_UNSIGNED: u16 = 8;
pub const SQL_DESC_UPDATABLE: u16 = 10;
pub const SQL_DESC_SEARCHABLE: u16 = 13;
pub const SQL_DESC_CASE_SENSITIVE: u16 = 12;
pub const SQL_DESC_AUTO_UNIQUE_VALUE: u16 = 11;
pub const SQL_DESC_NUM_PREC_RADIX: u16 = 32;
pub const SQL_DESC_FIXED_PREC_SCALE: u16 = 9;
pub const SQL_DESC_UNNAMED: u16 = 1012;
pub const SQL_DESC_NULLABLE: u16 = 1008;
pub const SQL_DESC_ALLOC_TYPE: u16 = 1099;
pub const SQL_DESC_ALLOC_AUTO: isize = 1;
pub const SQL_DESC_ALLOC_USER: isize = 2;
pub const SQL_DESC_ARRAY_SIZE: u16 = 20;
pub const SQL_DESC_ARRAY_STATUS_PTR: u16 = 21;
pub const SQL_DESC_BIND_OFFSET_PTR: u16 = 24;
pub const SQL_DESC_BIND_TYPE: u16 = 25;
pub const SQL_DESC_ROWS_PROCESSED_PTR: u16 = 26;
pub const SQL_DESC_DATA_PTR: u16 = 1010;
pub const SQL_DESC_INDICATOR_PTR: u16 = 1009;
pub const SQL_DESC_OCTET_LENGTH_PTR: u16 = 1014;
pub const SQL_DESC_PARAMETER_TYPE: u16 = 33;

// SQLGetFunctions selectors and answers (`um/sql.h`, `um/sqlext.h`).
pub const SQL_API_ALL_FUNCTIONS: u16 = 0;
pub const SQL_API_ODBC3_ALL_FUNCTIONS: u16 = 999;
pub const SQL_API_ODBC3_ALL_FUNCTIONS_SIZE: usize = 250;
pub const SQL_API_ALL_FUNCTIONS_SIZE: usize = 100;
pub const SQL_API_SQLFETCH: u16 = 13;
pub const SQL_API_SQLFETCHSCROLL: u16 = 1021;
pub const SQL_API_SQLCANCEL: u16 = 5;
pub const SQL_API_SQLCANCELHANDLE: u16 = 1550;
pub const SQL_API_SQLSETCURSORNAME: u16 = 21;
pub const SQL_API_SQLGETCURSORNAME: u16 = 17;
pub const SQL_API_SQLPREPARE: u16 = 19;
pub const SQL_API_SQLCOLUMNS: u16 = 40;
pub const SQL_API_SQLGETFUNCTIONS: u16 = 44;
pub const SQL_API_SQLGETTYPEINFO: u16 = 47;
pub const SQL_API_SQLTABLES: u16 = 54;
pub const SQL_API_SQLGETCONNECTATTR: u16 = 1007;
pub const SQL_API_SQLENDTRAN: u16 = 1005;
pub const SQL_API_SQLPROCEDURECOLUMNS: u16 = 66;
pub const SQL_API_SQLCOLUMNPRIVILEGES: u16 = 56;
pub const SQL_API_SQLTABLEPRIVILEGES: u16 = 70;
pub const SQL_API_SQLDRIVERS: u16 = 71;
pub const SQL_TRUE: u16 = 1;
pub const SQL_FALSE: u16 = 0;

/// Canonicalize a test temp path so it matches the long path that
/// `GetFinalPathNameByHandleW` returns (GitHub Actions `TEMP` is an 8.3 path).
pub fn long_temp_path(path: &Path) -> PathBuf {
    let canonical = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let text = canonical.to_string_lossy().into_owned();
    let stripped = text.strip_prefix(r"\\?\").unwrap_or(&text);
    PathBuf::from(stripped)
}

/// The built `flex_odbc.dll` to load.
///
/// `FLEX_ODBC_DLL` overrides everything. Otherwise both profiles are searched
/// and the **most recently modified** candidate wins, so a plain
/// `cargo build -p flex-odbc` is tested instead of a stale `--release` build.
/// Loading the older of two existing DLLs silently tests the wrong binary; if
/// that is what the search settles on, it prints which file won so the cause is
/// visible rather than a confusing missing export. Only the direct build
/// artifacts are considered: `target/<profile>/build/` outputs are excluded
/// because feature unification in a dependency build can change their exports.
pub fn dll_path() -> PathBuf {
    if let Some(path) = std::env::var_os("FLEX_ODBC_DLL") {
        return PathBuf::from(path);
    }

    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let target_dir = std::env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| manifest.join("../../target"));

    let mut candidates: Vec<PathBuf> = Vec::new();
    for profile in ["release", "debug"] {
        let candidate = target_dir.join(profile).join("flex_odbc.dll");
        if candidate.is_file() {
            candidates.push(candidate);
        }
    }

    // Most recently written wins, so the tested binary matches the latest
    // build. `max_by_key` returns the last maximum on ties, and candidates are
    // pushed release-then-debug, so an exact tie selects the debug DLL; the
    // result is deterministic either way.
    let chosen = candidates
        .into_iter()
        .filter_map(|path| {
            let modified = std::fs::metadata(&path).ok()?.modified().ok()?;
            Some((path, modified))
        })
        .max_by_key(|(_, modified)| *modified)
        .map(|(path, _)| path);

    match chosen {
        Some(path) => {
            eprintln!("abi tests: loading {}", path.display());
            path
        }
        None => {
            panic!("flex_odbc.dll not found; run `cargo build -p flex-odbc` or set FLEX_ODBC_DLL")
        }
    }
}

pub fn mock_sidecar_path() -> PathBuf {
    let name = format!("flex-odbc-mock-sidecar{}", std::env::consts::EXE_SUFFIX);
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let target_dir = std::env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            manifest
                .parent()
                .and_then(Path::parent)
                .expect("the repository root above sdk/abi-tests")
                .join("target")
        });

    for profile in ["debug", "release"] {
        let candidate = target_dir.join(profile).join(&name);
        if candidate.is_file() {
            return candidate;
        }
    }

    target_dir.join("debug").join(name)
}

pub fn library() -> Library {
    let path = dll_path();
    // SAFETY: loading a DLL is inherently unsafe; the test asserts the expected
    // ABI below.
    unsafe { Library::new(&path) }
        .unwrap_or_else(|error| panic!("could not load {}: {error}", path.display()))
}

/// The built mock sidecar path, asserting that it exists.
pub fn mock_path() -> PathBuf {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );
    mock
}

/// A driver configuration fixture backed by the mock sidecar at `mock`.
pub fn mock_config_at(mock: &Path) -> DriverConfigFixture {
    DriverConfigFixture::with_sidecar(mock)
}

/// A driver configuration fixture backed by the built mock sidecar.
pub fn mock_config() -> DriverConfigFixture {
    mock_config_at(&mock_path())
}

/// Run `body` against the real DLL with the mock sidecar as its
/// implementation, holding the process-global config lock for the duration.
pub fn with_mock(body: impl FnOnce(&Library)) {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let _config = DriverConfigFixture::with_sidecar(mock.as_path());

    let library = library();
    body(&library);
}

/// Run `body` against the real DLL with the mock sidecar in `mode` and the
/// extra mock environment values.
pub fn with_mock_env(mode: &str, extra: &[(&'static str, &str)], body: impl FnOnce(&Library)) {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let _config = DriverConfigFixture::with_sidecar(mock.as_path());

    let env = EnvGuard::new();
    env.set("MOCK_SIDECAR_MODE", mode);
    for &(name, value) in extra {
        env.set(name, value);
    }

    let library = library();
    body(&library);
}

/// An allocated environment and connection pair.
pub struct Handles {
    pub env: SqlHandle,
    pub dbc: SqlHandle,
}

/// Allocate an ENV and a DBC through the real DLL.
pub fn alloc_pair(library: &Library) -> Handles {
    // SAFETY: the symbols have the ODBC ABI asserted above.
    let alloc: Symbol<AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let mut env: SqlHandle = std::ptr::null_mut();
    // SAFETY: the output pointer is writable and the input is null.
    assert_eq!(
        unsafe { alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env) },
        SQL_SUCCESS
    );
    let mut dbc: SqlHandle = std::ptr::null_mut();
    // SAFETY: the output pointer is writable and the environment is live.
    assert_eq!(unsafe { alloc(SQL_HANDLE_DBC, env, &mut dbc) }, SQL_SUCCESS);
    Handles { env, dbc }
}

/// Free a DBC and its ENV through the real DLL.
pub fn free_pair(library: &Library, handles: &Handles) {
    // SAFETY: both handles are live.
    let free: Symbol<FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    assert_eq!(unsafe { free(SQL_HANDLE_DBC, handles.dbc) }, SQL_SUCCESS);
    assert_eq!(unsafe { free(SQL_HANDLE_ENV, handles.env) }, SQL_SUCCESS);
}

/// Connect with `SQLConnect` against the mock data source named `mock`.
pub fn sql_connect(library: &Library, dbc: SqlHandle, user: &str, password: &str) -> SqlReturn {
    sql_connect_to(library, dbc, "mock", user, password)
}

/// Connect with `SQLConnect` against the data source named `server`.
pub fn sql_connect_to(
    library: &Library,
    dbc: SqlHandle,
    server: &str,
    user: &str,
    password: &str,
) -> SqlReturn {
    let connect: Symbol<ConnectFn> = unsafe { library.get(b"SQLConnect\0") }.expect("SQLConnect");
    let mut server = server.as_bytes().to_vec();
    server.push(0);
    let mut user = user.as_bytes().to_vec();
    user.push(0);
    let mut password = password.as_bytes().to_vec();
    password.push(0);
    // SAFETY: the buffers are NUL-terminated and the handle is live.
    unsafe {
        connect(
            dbc,
            server.as_mut_ptr(),
            SQL_NTS_LEN,
            user.as_mut_ptr(),
            SQL_NTS_LEN,
            password.as_mut_ptr(),
            SQL_NTS_LEN,
        )
    }
}

/// Connect with `SQLDriverConnect` and the NOPROMPT completion mode.
pub fn driver_connect(library: &Library, dbc: SqlHandle, text: &str) -> SqlReturn {
    let connect: Symbol<DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let mut input = text.as_bytes().to_vec();
    input.push(0);
    let mut output = [0u8; 512];
    // SAFETY: the input is NUL-terminated and the output is writable.
    unsafe {
        connect(
            dbc,
            std::ptr::null_mut(),
            input.as_mut_ptr(),
            SQL_NTS_LEN,
            output.as_mut_ptr(),
            output.len() as i16,
            std::ptr::null_mut(),
            SQL_DRIVER_NOPROMPT,
        )
    }
}

fn read_u16(bytes: &[u8], offset: usize) -> Result<u16, String> {
    let slice = bytes
        .get(offset..offset + 2)
        .ok_or_else(|| format!("PE file is truncated at offset {offset}"))?;
    Ok(u16::from_le_bytes([slice[0], slice[1]]))
}

fn read_u32(bytes: &[u8], offset: usize) -> Result<u32, String> {
    let slice = bytes
        .get(offset..offset + 4)
        .ok_or_else(|| format!("PE file is truncated at offset {offset}"))?;
    Ok(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

/// Enumerate the names in a PE image's export directory by reading the file
/// bytes. Handles both PE32 and PE32+; libloading alone cannot report extras.
pub fn pe_export_names(bytes: &[u8]) -> Result<Vec<String>, String> {
    if bytes.get(0..2) != Some(b"MZ") {
        return Err("missing MZ signature".to_string());
    }
    let pe_offset = read_u32(bytes, 0x3C)? as usize;
    if bytes.get(pe_offset..pe_offset + 4) != Some(b"PE\0\0") {
        return Err("missing PE signature".to_string());
    }

    let coff = pe_offset + 4;
    let number_of_sections = read_u16(bytes, coff + 2)? as usize;
    let optional_size = read_u16(bytes, coff + 16)? as usize;
    let optional = coff + 20;

    // The data directories sit after different-sized fixed optional headers in
    // PE32 and PE32+.
    let (directories, number_of_directories) = match read_u16(bytes, optional)? {
        0x10B => (96, 92),
        0x20B => (112, 108),
        magic => return Err(format!("unknown PE optional header magic 0x{magic:04X}")),
    };
    if read_u32(bytes, optional + number_of_directories)? == 0 {
        return Ok(Vec::new());
    }
    let export_rva = read_u32(bytes, optional + directories)? as usize;
    let export_size = read_u32(bytes, optional + directories + 4)? as usize;
    if export_rva == 0 || export_size == 0 {
        return Ok(Vec::new());
    }

    let sections = optional + optional_size;
    let mut section_ranges = Vec::with_capacity(number_of_sections);
    for index in 0..number_of_sections {
        let header = sections + index * 40;
        let virtual_address = read_u32(bytes, header + 12)? as usize;
        let raw_size = read_u32(bytes, header + 16)? as usize;
        let raw_pointer = read_u32(bytes, header + 20)? as usize;
        section_ranges.push((virtual_address, raw_size, raw_pointer));
    }
    let rva_to_offset = |rva: usize| -> Result<usize, String> {
        for &(virtual_address, raw_size, raw_pointer) in &section_ranges {
            if rva >= virtual_address && rva < virtual_address + raw_size {
                return Ok(raw_pointer + (rva - virtual_address));
            }
        }
        Err(format!("RVA 0x{rva:X} is not in any section"))
    };

    let export = rva_to_offset(export_rva)?;
    let ordinal_base = read_u32(bytes, export + 16)? as usize;
    let number_of_functions = read_u32(bytes, export + 20)? as usize;
    let number_of_names = read_u32(bytes, export + 24)? as usize;
    let address_of_functions = rva_to_offset(read_u32(bytes, export + 28)? as usize)?;
    let address_of_names = rva_to_offset(read_u32(bytes, export + 32)? as usize)?;
    let address_of_name_ordinals = rva_to_offset(read_u32(bytes, export + 36)? as usize)?;
    if number_of_functions > bytes.len() / 4 || number_of_names > bytes.len() / 4 {
        return Err(format!(
            "export directory claims {number_of_functions} functions and {number_of_names} names, larger than the file"
        ));
    }

    let mut named = vec![false; number_of_functions];
    let mut names = Vec::new();
    for index in 0..number_of_names {
        let name_rva = read_u32(bytes, address_of_names + index * 4)? as usize;
        let name_offset = rva_to_offset(name_rva)?;
        let rest = bytes
            .get(name_offset..)
            .ok_or_else(|| format!("export name at offset {name_offset} is out of bounds"))?;
        let length = rest
            .iter()
            .position(|&byte| byte == 0)
            .ok_or_else(|| format!("export name at offset {name_offset} is unterminated"))?;
        let name = std::str::from_utf8(&rest[..length])
            .map_err(|error| format!("export name is not UTF-8: {error}"))?;
        names.push(name.to_string());
        let ordinal_index = read_u16(bytes, address_of_name_ordinals + index * 2)? as usize;
        let slot = named
            .get_mut(ordinal_index)
            .ok_or_else(|| format!("export name {name} has an out-of-range ordinal index"))?;
        *slot = true;
    }

    for (index, is_named) in named.iter().enumerate() {
        if *is_named {
            continue;
        }
        let function_rva = read_u32(bytes, address_of_functions + index * 4)?;
        if function_rva != 0 {
            return Err(format!(
                "ordinal-only export {} has no name",
                ordinal_base + index
            ));
        }
    }
    Ok(names)
}

/// The test-only exports a `test-trust-roots` driver DLL may add.
pub const TEST_SEAM_EXPORTS: [&str; 3] = [
    "FlexOdbcTestSetTrustRoots",
    "FlexOdbcTestClearTrustRoots",
    "FlexOdbcTestFlushTrace",
];

/// Whether `path` names the test driver DLL: a path under `test-dll` or a file
/// stem ending in `_test`.
pub fn is_test_dll_path(path: &Path) -> bool {
    let text = path
        .to_string_lossy()
        .replace('\\', "/")
        .to_ascii_lowercase();
    if text.contains("test-dll") {
        return true;
    }
    path.file_stem()
        .and_then(|stem| stem.to_str())
        .is_some_and(|stem| stem.to_ascii_lowercase().ends_with("_test"))
}

/// The export names in `actual` that are not in `expected`. A test DLL may
/// additionally export the known test seams; a release DLL may not.
pub fn unexpected_export_names(test_dll: bool, expected: &[&str], actual: &[&str]) -> Vec<String> {
    actual
        .iter()
        .filter(|name| {
            if expected.contains(name) {
                return false;
            }
            if test_dll && TEST_SEAM_EXPORTS.contains(name) {
                return false;
            }
            true
        })
        .map(|name| (*name).to_string())
        .collect()
}

/// The SQLSTATE of the first diagnostic record on `handle`.
pub fn diag_state(library: &Library, handle_type: i16, handle: SqlHandle) -> String {
    let get: Symbol<GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let mut state = [0u8; 6];
    let mut native: i32 = 0;
    // SAFETY: the buffers are sized and the handle is live.
    let return_code = unsafe {
        get(
            handle_type,
            handle,
            1,
            state.as_mut_ptr(),
            &mut native,
            std::ptr::null_mut(),
            0,
            std::ptr::null_mut(),
        )
    };
    assert_eq!(return_code, SQL_SUCCESS, "no diagnostic record");
    String::from_utf8_lossy(&state[..5]).into_owned()
}

/// The message text of the first diagnostic record on `handle`.
pub fn diag_message(library: &Library, handle_type: i16, handle: SqlHandle) -> String {
    let get: Symbol<GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let mut state = [0u8; 6];
    let mut native: i32 = 0;
    let mut message = [0u8; 512];
    let mut length: i16 = 0;
    // SAFETY: the buffers are sized and the handle is live.
    let return_code = unsafe {
        get(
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
    assert!(
        return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO,
        "missing diagnostic record (SQLGetDiagRec returned {return_code})"
    );
    let length = (length.max(0) as usize).min(message.len());
    String::from_utf8_lossy(&message[..length]).into_owned()
}

/// Write a user-scope ODBC.INI data source into the fixture's test root.
pub fn seed_user_dsn(name: &str, values: &BTreeMap<String, String>) {
    seed_user_dsn_for(name, "flex-odbc", values);
}

/// Write a user-scope ODBC.INI data source with an explicit `Driver=` value.
pub fn seed_user_dsn_for(name: &str, driver: &str, values: &BTreeMap<String, String>) {
    use flex_odbc::setup_engine::registry::{OdbcIni, Scope};
    OdbcIni::from_env()
        .write_dsn(Scope::User, name, driver, values)
        .unwrap_or_else(|error| panic!("seed DSN {name}: {error:?}"));
}

/// Count the whole lines equal to `line` in the mock sidecar's report.
pub fn report_count(path: &Path, line: &str) -> usize {
    std::fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .filter(|entry| *entry == line)
        .count()
}

/// Wait, bounded, until the mock sidecar's report contains at least `count`
/// lines equal to `line`.
pub fn wait_for_report_count(path: &Path, line: &str, count: usize, timeout: Duration) {
    let deadline = Instant::now() + timeout;
    loop {
        if report_count(path, line) >= count {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "the mock never reported {line:?} {count} time(s); report: {:?}",
            std::fs::read_to_string(path).unwrap_or_default()
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Wait, bounded, until the mock sidecar's report contains `line`.
pub fn wait_for_report(path: &Path, line: &str, timeout: Duration) {
    wait_for_report_count(path, line, 1, timeout);
}

/// Read a `SQLULEN`-width statement attribute through the real DLL.
pub fn get_stmt_ulen(get: GetAttrFn, stmt: SqlHandle, attribute: i32) -> (SqlReturn, usize) {
    let mut value: usize = 0;
    let mut length: i32 = 0;
    // SAFETY: the caller passes a live statement handle and the output buffer
    // is a SQLULEN.
    let return_code = unsafe {
        get(
            stmt,
            attribute,
            std::ptr::addr_of_mut!(value).cast(),
            std::mem::size_of::<usize>() as i32,
            &mut length,
        )
    };
    (return_code, value)
}

/// Read a `SQLUINTEGER`-width statement attribute through the real DLL.
pub fn get_stmt_uinteger(get: GetAttrFn, stmt: SqlHandle, attribute: i32) -> (SqlReturn, u32) {
    let mut value: u32 = 0;
    let mut length: i32 = 0;
    // SAFETY: the caller passes a live statement handle and the output buffer
    // is a SQLUINTEGER.
    let return_code = unsafe {
        get(
            stmt,
            attribute,
            std::ptr::addr_of_mut!(value).cast(),
            4,
            &mut length,
        )
    };
    (return_code, value)
}

/// Read a `SQLUINTEGER`-width environment attribute through the real DLL.
pub fn get_env_uinteger(
    get: GetAttrFn,
    env: SqlHandle,
    attribute: i32,
    buffer_length: i32,
    length: *mut i32,
) -> (SqlReturn, u32) {
    let mut value: u32 = 0xDEAD_BEEF;
    // SAFETY: the caller passes a live environment handle and the output
    // buffer is a SQLUINTEGER.
    let return_code = unsafe {
        get(
            env,
            attribute,
            std::ptr::addr_of_mut!(value).cast(),
            buffer_length,
            length,
        )
    };
    (return_code, value)
}

/// Read a `SQLPOINTER`-width statement attribute through the real DLL.
pub fn get_stmt_pointer(get: GetAttrFn, stmt: SqlHandle, attribute: i32) -> (SqlReturn, SqlHandle) {
    let mut value: SqlHandle = std::ptr::null_mut();
    let mut length: i32 = 0;
    // SAFETY: the caller passes a live statement handle and the output buffer
    // is a SQLPOINTER.
    let return_code = unsafe {
        get(
            stmt,
            attribute,
            std::ptr::addr_of_mut!(value).cast(),
            std::mem::size_of::<SqlHandle>() as i32,
            &mut length,
        )
    };
    (return_code, value)
}

/// Call `SQLSetCursorName` with a NUL-terminated (or explicitly sized) buffer.
pub fn set_name(set: SetCursorNameFn, stmt: SqlHandle, name: &mut [u8], length: i16) -> SqlReturn {
    // SAFETY: the statement handle is live and the buffer is readable for
    // `length` bytes, or NUL-terminated for SQL_NTS (-3).
    unsafe { set(stmt, name.as_mut_ptr(), length) }
}

/// Call `SQLSetCursorNameW` with a NUL-terminated (or explicitly sized) UTF-16
/// buffer.
pub fn set_name_w(
    set: SetCursorNameWFn,
    stmt: SqlHandle,
    name: &mut [u16],
    length: i16,
) -> SqlReturn {
    // SAFETY: the statement handle is live and the buffer is readable for
    // `length` units, or NUL-terminated for SQL_NTS (-3).
    unsafe { set(stmt, name.as_mut_ptr(), length) }
}

/// Call `SQLGetCursorName` with a sized output buffer.
pub fn get_name(
    get: GetCursorNameFn,
    stmt: SqlHandle,
    name: &mut [u8],
    buffer_length: i16,
    length: &mut i16,
) -> SqlReturn {
    // SAFETY: the statement handle is live and the buffer is writable for
    // `buffer_length` bytes when it is non-negative.
    unsafe { get(stmt, name.as_mut_ptr(), buffer_length, length) }
}

/// Call `SQLGetCursorNameW` with a sized unit buffer.
pub fn get_name_w(
    get: GetCursorNameWFn,
    stmt: SqlHandle,
    name: &mut [u16],
    buffer_length: i16,
    length: &mut i16,
) -> SqlReturn {
    // SAFETY: the statement handle is live and the buffer is writable for
    // `buffer_length` units when it is non-negative.
    unsafe { get(stmt, name.as_mut_ptr(), buffer_length, length) }
}

/// Encode a `&str` as UTF-16LE and append the terminating NUL unit.
pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn sql_func_exists(bitmap: &[u16], function_id: u16) -> bool {
    let word = usize::from(function_id >> 4);
    bitmap
        .get(word)
        .is_some_and(|value| value & (1 << (function_id & 0x000F)) != 0)
}

/// The SQLSTATE of the first diagnostic record.
pub fn diagnostic_state(
    get_diag_rec: GetDiagRecFn,
    handle_type: i16,
    handle: SqlHandle,
) -> [u8; 5] {
    let mut state = [0u8; 6];
    let mut native_error: i32 = 0;
    let mut message = [0u8; 64];
    let mut length: i16 = 0;
    // SAFETY: buffers are sized for the call.
    let return_code = unsafe {
        get_diag_rec(
            handle_type,
            handle,
            1,
            state.as_mut_ptr(),
            &mut native_error,
            message.as_mut_ptr(),
            message.len() as i16,
            &mut length,
        )
    };
    // A long message is truncated to this buffer, which still returns the
    // record with SQL_SUCCESS_WITH_INFO.
    assert!(
        return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO,
        "missing diagnostic record (SQLGetDiagRec returned {return_code})"
    );
    let mut sql_state = [0u8; 5];
    sql_state.copy_from_slice(&state[..5]);
    sql_state
}

/// The return code of `SQLGetDiagRec` for record 1, used to assert an empty
/// diagnostic sink.
pub fn diagnostic_return(
    get_diag_rec: GetDiagRecFn,
    handle_type: i16,
    handle: SqlHandle,
) -> SqlReturn {
    let mut state = [0u8; 6];
    let mut native_error: i32 = 0;
    let mut message = [0u8; 64];
    let mut length: i16 = 0;
    // SAFETY: buffers are sized for the call.
    unsafe {
        get_diag_rec(
            handle_type,
            handle,
            1,
            state.as_mut_ptr(),
            &mut native_error,
            message.as_mut_ptr(),
            message.len() as i16,
            &mut length,
        )
    }
}

/// An integer descriptor field's value travels in `ValuePtr` itself, not in
/// the memory it points at.
pub fn descriptor_integer(value: isize) -> *mut c_void {
    value as usize as *mut c_void
}

/// Execute a query and fetch its first row through the DLL.
///
/// # Safety
///
/// The statement handle is live and the SQL text is NUL-terminated.
pub unsafe fn positioned(exec_direct: ExecDirectFn, fetch: FetchFn, stmt: SqlHandle, sql: &[u8]) {
    let mut text = sql.to_vec();
    assert_eq!(
        unsafe { exec_direct(stmt, text.as_mut_ptr(), -3) },
        SQL_SUCCESS
    );
    assert_eq!(unsafe { fetch(stmt) }, SQL_SUCCESS);
}

/// Allocate a config-failed ENV and a host-only DBC through the DLL.
///
/// # Safety
///
/// The entrypoints must be resolved from a loaded driver.
pub unsafe fn config_failed_handles(
    alloc: AllocHandleFn,
    set_env_attr: SetEnvAttrFn,
) -> (SqlHandle, SqlHandle) {
    let mut env: SqlHandle = std::ptr::null_mut();
    assert_eq!(
        unsafe { alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env) },
        SQL_SUCCESS
    );
    assert!(!env.is_null());
    assert_eq!(
        unsafe { set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0) },
        SQL_SUCCESS
    );
    let mut dbc: SqlHandle = std::ptr::null_mut();
    assert_eq!(unsafe { alloc(SQL_HANDLE_DBC, env, &mut dbc) }, SQL_SUCCESS);
    assert!(!dbc.is_null());
    (env, dbc)
}

/// The message text of the first diagnostic record.
pub fn diagnostic_message(
    get_diag_rec: GetDiagRecFn,
    handle_type: i16,
    handle: SqlHandle,
) -> Vec<u8> {
    let mut state = [0u8; 6];
    let mut native_error: i32 = 0;
    let mut message = [0u8; 256];
    let mut length: i16 = 0;
    // SAFETY: buffers are sized for the call.
    let return_code = unsafe {
        get_diag_rec(
            handle_type,
            handle,
            1,
            state.as_mut_ptr(),
            &mut native_error,
            message.as_mut_ptr(),
            message.len() as i16,
            &mut length,
        )
    };
    assert!(
        return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO,
        "missing diagnostic record (SQLGetDiagRec returned {return_code})"
    );
    message[..length as usize].to_vec()
}
