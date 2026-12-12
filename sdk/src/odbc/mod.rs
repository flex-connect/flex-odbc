//! ODBC C types and constants, hand-rolled.
//!
//! `odbc-sys` is deliberately not used: it is built for applications that link
//! the Driver Manager and carries `odbc32` link metadata, while a driver DLL
//! must not import the Driver Manager. We only need a handful of aliases.

use std::ffi::c_void;

pub mod attributes;
pub mod auth;
pub mod connect;
pub mod convert;
pub mod descriptor;
pub mod diag;
pub mod ffi;
pub mod functions;
pub mod handles;
pub mod info;
pub mod parameters;
pub mod response;
pub mod result_set;
pub mod sql_normalize;
pub mod type_info;

pub use functions::*;

pub type SQLCHAR = u8;
pub type SQLWCHAR = u16;
pub type SQLSMALLINT = i16;
pub type SQLUSMALLINT = u16;
pub type SQLINTEGER = i32;
pub type SQLUINTEGER = u32;
pub type SQLLEN = isize;
pub type SQLULEN = usize;
pub type SQLRETURN = SQLSMALLINT;

pub type SQLHANDLE = *mut c_void;
pub type SQLHENV = SQLHANDLE;
pub type SQLHDBC = SQLHANDLE;
pub type SQLHSTMT = SQLHANDLE;
pub type SQLHDESC = SQLHANDLE;
pub type SQLHWND = *mut c_void;
pub type SQLPOINTER = *mut c_void;

pub const SQL_NULL_HANDLE: SQLHANDLE = std::ptr::null_mut();

pub const SQL_SUCCESS: SQLRETURN = 0;
pub const SQL_SUCCESS_WITH_INFO: SQLRETURN = 1;
pub const SQL_NO_DATA: SQLRETURN = 100;
pub const SQL_ERROR: SQLRETURN = -1;
pub const SQL_INVALID_HANDLE: SQLRETURN = -2;
/// The execute needs data-at-execution values: the application must supply
/// them through `SQLParamData`/`SQLPutData`.
pub const SQL_NEED_DATA: SQLRETURN = 99;

/// A negative length meaning "the string is null-terminated".
pub const SQL_NTS: SQLSMALLINT = -3;

/// `SQLEndTran` completion types.
pub const SQL_COMMIT: SQLSMALLINT = 0;
pub const SQL_ROLLBACK: SQLSMALLINT = 1;

pub const SQL_HANDLE_ENV: SQLSMALLINT = 1;
pub const SQL_HANDLE_DBC: SQLSMALLINT = 2;
pub const SQL_HANDLE_STMT: SQLSMALLINT = 3;
pub const SQL_HANDLE_DESC: SQLSMALLINT = 4;

pub const SQL_OV_ODBC2: SQLINTEGER = 2;
pub const SQL_OV_ODBC3: SQLINTEGER = 3;
/// ODBC 3.8, above this driver's ODBC 3.5 conformance target; `SQLSetEnvAttr`
/// rejects it with `HY024` and `SQLGetEnvAttr` never reports it.
pub const SQL_OV_ODBC3_80: SQLINTEGER = 380;

/// `SQLSetEnvAttr`/`SQLGetEnvAttr` identifiers.
pub const SQL_ATTR_OUTPUT_NTS: SQLINTEGER = 10001;
pub const SQL_ATTR_ODBC_VERSION: SQLINTEGER = 200;
pub const SQL_ATTR_CONNECTION_POOLING: SQLINTEGER = 201;
pub const SQL_ATTR_CP_MATCH: SQLINTEGER = 202;
/// The defined `SQL_ATTR_CP_MATCH` values. The driver does not implement the
/// attribute, so both are rejected with `HYC00`.
pub const SQL_CP_STRICT_MATCH: SQLUINTEGER = 0;
pub const SQL_CP_RELAXED_MATCH: SQLUINTEGER = 1;

/// `SQLSetStmtAttr`/`SQLGetStmtAttr` identifiers.
pub const SQL_ATTR_QUERY_TIMEOUT: SQLINTEGER = 0;
pub const SQL_ATTR_MAX_ROWS: SQLINTEGER = 1;
pub const SQL_ATTR_NOSCAN: SQLINTEGER = 2;
pub const SQL_ATTR_MAX_LENGTH: SQLINTEGER = 3;
pub const SQL_ATTR_ASYNC_ENABLE: SQLINTEGER = 4;
pub const SQL_ATTR_ROW_BIND_TYPE: SQLINTEGER = 5;
pub const SQL_ATTR_CURSOR_TYPE: SQLINTEGER = 6;
pub const SQL_ATTR_CONCURRENCY: SQLINTEGER = 7;
pub const SQL_ATTR_SIMULATE_CURSOR: SQLINTEGER = 10;
pub const SQL_ATTR_RETRIEVE_DATA: SQLINTEGER = 11;
pub const SQL_ATTR_USE_BOOKMARKS: SQLINTEGER = 12;
pub const SQL_ATTR_ROW_NUMBER: SQLINTEGER = 14;
pub const SQL_ATTR_ENABLE_AUTO_IPD: SQLINTEGER = 15;
pub const SQL_ATTR_FETCH_BOOKMARK_PTR: SQLINTEGER = 16;
pub const SQL_ATTR_PARAM_BIND_OFFSET_PTR: SQLINTEGER = 17;
pub const SQL_ATTR_PARAM_BIND_TYPE: SQLINTEGER = 18;
pub const SQL_ATTR_PARAM_OPERATION_PTR: SQLINTEGER = 19;
pub const SQL_ATTR_PARAM_STATUS_PTR: SQLINTEGER = 20;
pub const SQL_ATTR_PARAMS_PROCESSED_PTR: SQLINTEGER = 21;
pub const SQL_ATTR_PARAMSET_SIZE: SQLINTEGER = 22;
pub const SQL_ATTR_ROW_BIND_OFFSET_PTR: SQLINTEGER = 23;
pub const SQL_ATTR_ROW_OPERATION_PTR: SQLINTEGER = 24;
pub const SQL_ATTR_ROW_STATUS_PTR: SQLINTEGER = 25;
pub const SQL_ATTR_ROWS_FETCHED_PTR: SQLINTEGER = 26;
pub const SQL_ATTR_ROW_ARRAY_SIZE: SQLINTEGER = 27;
/// ODBC 2.x alias for `SQL_ATTR_ROW_ARRAY_SIZE` (ADR 0010 decision 7).
pub const SQL_ROWSET_SIZE: SQLINTEGER = 9;
/// The keyset size has no keyset cursor; the value is always 0.
pub const SQL_ATTR_KEYSET_SIZE: SQLINTEGER = 8;
pub const SQL_ATTR_CURSOR_SCROLLABLE: SQLINTEGER = -1;
pub const SQL_ATTR_CURSOR_SENSITIVITY: SQLINTEGER = -2;
pub const SQL_ATTR_APP_ROW_DESC: SQLINTEGER = 10010;
pub const SQL_ATTR_APP_PARAM_DESC: SQLINTEGER = 10011;
pub const SQL_ATTR_IMP_ROW_DESC: SQLINTEGER = 10012;
pub const SQL_ATTR_IMP_PARAM_DESC: SQLINTEGER = 10013;

/// `SQLSetConnectAttr`/`SQLGetConnectAttr` identifiers.
pub const SQL_ATTR_ACCESS_MODE: SQLINTEGER = 101;
pub const SQL_ATTR_AUTOCOMMIT: SQLINTEGER = 102;
pub const SQL_ATTR_LOGIN_TIMEOUT: SQLINTEGER = 103;
pub const SQL_ATTR_TRACE: SQLINTEGER = 104;
pub const SQL_ATTR_TRACEFILE: SQLINTEGER = 105;
pub const SQL_ATTR_TRANSLATE_LIB: SQLINTEGER = 106;
pub const SQL_ATTR_TRANSLATE_OPTION: SQLINTEGER = 107;
pub const SQL_ATTR_TXN_ISOLATION: SQLINTEGER = 108;
pub const SQL_ATTR_CURRENT_CATALOG: SQLINTEGER = 109;
pub const SQL_ATTR_ODBC_CURSORS: SQLINTEGER = 110;
pub const SQL_ATTR_QUIET_MODE: SQLINTEGER = 111;
pub const SQL_ATTR_PACKET_SIZE: SQLINTEGER = 112;
pub const SQL_ATTR_CONNECTION_TIMEOUT: SQLINTEGER = 113;
pub const SQL_ATTR_DISCONNECT_BEHAVIOR: SQLINTEGER = 114;
pub const SQL_ATTR_ENLIST_IN_DTC: SQLINTEGER = 1207;
pub const SQL_ATTR_ENLIST_IN_XA: SQLINTEGER = 1208;
pub const SQL_ATTR_CONNECTION_DEAD: SQLINTEGER = 1209;
pub const SQL_ATTR_AUTO_IPD: SQLINTEGER = 10001;
pub const SQL_ATTR_METADATA_ID: SQLINTEGER = 10014;

/// Attribute values shared by the statement and connection attribute calls.
pub const SQL_NOSCAN_OFF: isize = 0;
pub const SQL_NOSCAN_ON: isize = 1;
pub const SQL_RD_OFF: isize = 0;
pub const SQL_RD_ON: isize = 1;
pub const SQL_ASYNC_ENABLE_OFF: isize = 0;
pub const SQL_ASYNC_ENABLE_ON: isize = 1;
pub const SQL_BIND_BY_COLUMN: isize = 0;
pub const SQL_CURSOR_FORWARD_ONLY: isize = 0;
pub const SQL_CURSOR_KEYSET_DRIVEN: isize = 1;
pub const SQL_CURSOR_DYNAMIC: isize = 2;
pub const SQL_CURSOR_STATIC: isize = 3;
pub const SQL_CONCUR_READ_ONLY: isize = 1;
pub const SQL_CONCUR_LOCK: isize = 2;
pub const SQL_CONCUR_ROWVER: isize = 3;
pub const SQL_CONCUR_VALUES: isize = 4;
pub const SQL_UB_OFF: isize = 0;
pub const SQL_UB_ON: isize = 1;
/// The ODBC 3.x variable-length bookmark mode.
pub const SQL_UB_VARIABLE: isize = 2;
pub const SQL_NONSCROLLABLE: isize = 0;
pub const SQL_SCROLLABLE: isize = 1;
pub const SQL_SENSITIVITY_UNSPECIFIED: isize = 0;
pub const SQL_SENSITIVITY_INSENSITIVE: isize = 1;
pub const SQL_SENSITIVITY_SENSITIVE: isize = 2;

/// `SQLFetchScroll`/`SQLExtendedFetch` orientations.
pub const SQL_FETCH_NEXT: SQLSMALLINT = 1;
pub const SQL_FETCH_FIRST: SQLSMALLINT = 2;
pub const SQL_FETCH_LAST: SQLSMALLINT = 3;
pub const SQL_FETCH_PRIOR: SQLSMALLINT = 4;
pub const SQL_FETCH_ABSOLUTE: SQLSMALLINT = 5;
pub const SQL_FETCH_RELATIVE: SQLSMALLINT = 6;
/// ODBC 2.x only; not a valid `SQLFetchScroll` orientation.
pub const SQL_FETCH_RESUME: SQLSMALLINT = 7;
pub const SQL_FETCH_BOOKMARK: SQLSMALLINT = 8;

/// `SQLGetInfo` cursor capability values (ADR 0010 section 8).
pub const SQL_SO_FORWARD_ONLY: SQLUINTEGER = 0x1;
pub const SQL_SO_STATIC: SQLUINTEGER = 0x10;
pub const SQL_SCCO_READ_ONLY: SQLUINTEGER = 0x1;
pub const SQL_SCCO_LOCK: SQLUINTEGER = 0x2;
pub const SQL_FD_FETCH_NEXT: SQLUINTEGER = 0x1;
pub const SQL_FD_FETCH_FIRST: SQLUINTEGER = 0x2;
pub const SQL_FD_FETCH_LAST: SQLUINTEGER = 0x4;
pub const SQL_FD_FETCH_PRIOR: SQLUINTEGER = 0x8;
pub const SQL_FD_FETCH_ABSOLUTE: SQLUINTEGER = 0x10;
pub const SQL_FD_FETCH_RELATIVE: SQLUINTEGER = 0x20;
pub const SQL_FD_FETCH_BOOKMARK: SQLUINTEGER = 0x80;
pub const SQL_CA1_NEXT: SQLUINTEGER = 0x1;
pub const SQL_CA1_ABSOLUTE: SQLUINTEGER = 0x2;
pub const SQL_CA1_RELATIVE: SQLUINTEGER = 0x4;
pub const SQL_CA1_BOOKMARK: SQLUINTEGER = 0x8;
/// `SQLSetPos` position bits and the one supported `LockType` (ADR 0010
/// decision 13).
pub const SQL_CA1_LOCK_NO_CHANGE: SQLUINTEGER = 0x20;
pub const SQL_CA1_POS_POSITION: SQLUINTEGER = 0x80;
pub const SQL_CA1_POS_UPDATE: SQLUINTEGER = 0x100;
pub const SQL_CA1_POS_DELETE: SQLUINTEGER = 0x200;
pub const SQL_CA1_POS_REFRESH: SQLUINTEGER = 0x400;
pub const SQL_CA2_READ_ONLY_CONCURRENCY: SQLUINTEGER = 0x1;
pub const SQL_CA2_LOCK_CONCURRENCY: SQLUINTEGER = 0x2;
pub const SQL_CA2_MAX_ROWS_SELECT: SQLUINTEGER = 0x80;
pub const SQL_CA2_MAX_ROWS_CATALOG: SQLUINTEGER = 0x800;
pub const SQL_CA2_CRC_EXACT: SQLUINTEGER = 0x0000_1000;
pub const SQL_CB_PRESERVE: SQLUSMALLINT = 2;
pub const SQL_MODE_READ_WRITE: isize = 0;
pub const SQL_MODE_READ_ONLY: isize = 1;
pub const SQL_AUTOCOMMIT_OFF: isize = 0;
pub const SQL_AUTOCOMMIT_ON: isize = 1;
pub const SQL_TXN_READ_UNCOMMITTED: isize = 1;
pub const SQL_TXN_READ_COMMITTED: isize = 2;
pub const SQL_TXN_REPEATABLE_READ: isize = 4;
pub const SQL_TXN_SERIALIZABLE: isize = 8;
pub const SQL_CD_FALSE: isize = 0;
pub const SQL_CD_TRUE: isize = 1;

/// A `StringLength` meaning "the value is the pointer itself".
pub const SQL_IS_POINTER: SQLINTEGER = -4;

pub const SQL_DRIVER_NOPROMPT: SQLUSMALLINT = 0;
pub const SQL_DRIVER_COMPLETE: SQLUSMALLINT = 1;
pub const SQL_DRIVER_PROMPT: SQLUSMALLINT = 2;
pub const SQL_DRIVER_COMPLETE_REQUIRED: SQLUSMALLINT = 3;

/// C target type for character data (`SQLGetData`).
pub use convert::SQL_C_CHAR;
pub use convert::types::SQL_C_BINARY as SQL_C_VARBOOKMARK;
/// The fixed-length bookmark C target; the same value as `SQL_C_ULONG`.
pub use convert::types::SQL_C_ULONG as SQL_C_BOOKMARK;

/// `SQLFreeStmt` options.
pub const SQL_CLOSE: SQLUSMALLINT = 0;
pub const SQL_DROP: SQLUSMALLINT = 1;
pub const SQL_UNBIND: SQLUSMALLINT = 2;
pub const SQL_RESET_PARAMS: SQLUSMALLINT = 3;

/// `SQLSpecialColumns` identifier types.
pub const SQL_BEST_ROWID: SQLSMALLINT = 1;
pub const SQL_ROWVER: SQLSMALLINT = 2;

/// `SQLDescribeCol`/`SQLDescribeParam` nullability (`SQL_DESC_NULLABLE`).
pub const SQL_NO_NULLS: SQLSMALLINT = 0;
pub const SQL_NULLABLE: SQLSMALLINT = 1;
pub const SQL_NULLABLE_UNKNOWN: SQLSMALLINT = 2;

/// `SQLColAttribute` numeric field identifiers.
pub const SQL_DESC_CONCISE_TYPE: SQLUSMALLINT = 2;
pub const SQL_COLUMN_LENGTH: SQLUSMALLINT = 3;
pub const SQL_COLUMN_PRECISION: SQLUSMALLINT = 4;
pub const SQL_COLUMN_SCALE: SQLUSMALLINT = 5;
pub const SQL_DESC_DISPLAY_SIZE: SQLUSMALLINT = 6;
pub const SQL_DESC_UNSIGNED: SQLUSMALLINT = 8;
pub const SQL_DESC_FIXED_PREC_SCALE: SQLUSMALLINT = 9;
pub const SQL_DESC_UPDATABLE: SQLUSMALLINT = 10;
pub const SQL_DESC_AUTO_UNIQUE_VALUE: SQLUSMALLINT = 11;
pub const SQL_DESC_CASE_SENSITIVE: SQLUSMALLINT = 12;
pub const SQL_DESC_SEARCHABLE: SQLUSMALLINT = 13;
pub const SQL_DESC_NUM_PREC_RADIX: SQLUSMALLINT = 32;
pub const SQL_DESC_COUNT: SQLUSMALLINT = 1001;
pub const SQL_DESC_TYPE: SQLUSMALLINT = 1002;
pub const SQL_DESC_LENGTH: SQLUSMALLINT = 1003;
pub const SQL_DESC_DATETIME_INTERVAL_CODE: SQLUSMALLINT = 1007;
pub const SQL_DESC_PRECISION: SQLUSMALLINT = 1005;
pub const SQL_DESC_SCALE: SQLUSMALLINT = 1006;
pub const SQL_DESC_NULLABLE: SQLUSMALLINT = 1008;
pub const SQL_DESC_UNNAMED: SQLUSMALLINT = 1012;
pub const SQL_DESC_OCTET_LENGTH: SQLUSMALLINT = 1013;

/// Descriptor header field identifiers and the allocation-type values.
pub const SQL_DESC_ARRAY_SIZE: SQLUSMALLINT = 20;
pub const SQL_DESC_ARRAY_STATUS_PTR: SQLUSMALLINT = 21;
pub const SQL_DESC_BIND_OFFSET_PTR: SQLUSMALLINT = 24;
pub const SQL_DESC_BIND_TYPE: SQLUSMALLINT = 25;
pub const SQL_DESC_ROWS_PROCESSED_PTR: SQLUSMALLINT = 26;
pub const SQL_DESC_ALLOC_TYPE: SQLUSMALLINT = 1099;
pub const SQL_DESC_ALLOC_AUTO: SQLSMALLINT = 1;
pub const SQL_DESC_ALLOC_USER: SQLSMALLINT = 2;

/// Descriptor record field identifiers exposed only through the descriptor
/// field API (`SQLColAttribute` reports the IRD subset).
pub const SQL_DESC_PARAMETER_TYPE: SQLUSMALLINT = 33;
pub const SQL_DESC_INDICATOR_PTR: SQLUSMALLINT = 1009;
pub const SQL_DESC_DATA_PTR: SQLUSMALLINT = 1010;
pub const SQL_DESC_OCTET_LENGTH_PTR: SQLUSMALLINT = 1014;

/// `SQLColAttribute` character field identifiers.
pub const SQL_DESC_TYPE_NAME: SQLUSMALLINT = 14;
pub const SQL_DESC_TABLE_NAME: SQLUSMALLINT = 15;
pub const SQL_DESC_SCHEMA_NAME: SQLUSMALLINT = 16;
pub const SQL_DESC_CATALOG_NAME: SQLUSMALLINT = 17;
pub const SQL_DESC_LABEL: SQLUSMALLINT = 18;
pub const SQL_DESC_BASE_COLUMN_NAME: SQLUSMALLINT = 22;
pub const SQL_DESC_BASE_TABLE_NAME: SQLUSMALLINT = 23;
pub const SQL_DESC_LITERAL_PREFIX: SQLUSMALLINT = 27;
pub const SQL_DESC_LITERAL_SUFFIX: SQLUSMALLINT = 28;
pub const SQL_DESC_LOCAL_TYPE_NAME: SQLUSMALLINT = 29;
pub const SQL_DESC_NAME: SQLUSMALLINT = 1011;

/// `StrLen_or_IndPtr` value for NULL data.
pub const SQL_NULL_DATA: SQLLEN = -1;
/// `StrLen_or_IndPtr` value for a data-at-execution parameter (ODBC 1.0 form).
pub const SQL_DATA_AT_EXEC: SQLLEN = -2;
/// `StrLen_or_IndPtr` value asking a procedure to use the parameter's default.
/// The driver has no procedure defaults, so execution is `07S01`.
pub const SQL_DEFAULT_PARAM: SQLLEN = -5;
/// `SQL_LEN_DATA_AT_EXEC(length)` is `SQL_LEN_DATA_AT_EXEC_OFFSET - length`; any
/// indicator at or below this offset is a data-at-execution marker.
pub const SQL_LEN_DATA_AT_EXEC_OFFSET: SQLLEN = -100;

/// `InputOutputType` values (`SQL_DESC_PARAMETER_TYPE`). The values match the
/// Windows SDK (`um/sqlext.h`): input 1, input/output 2, output 4, and the
/// ODBC 3.8 streamed kinds 8 and 16.
pub const SQL_PARAM_INPUT: SQLSMALLINT = 1;
pub const SQL_PARAM_INPUT_OUTPUT: SQLSMALLINT = 2;
pub const SQL_PARAM_OUTPUT: SQLSMALLINT = 4;
/// Data-at-execution and streamed parameter types. These are defined by the
/// reference but not implemented: `SQLBindParameter` reports `HYC00`.
pub const SQL_PARAM_TYPE_UNKNOWN: SQLSMALLINT = 0;
pub const SQL_PARAM_INPUT_OUTPUT_STREAM: SQLSMALLINT = 8;
pub const SQL_PARAM_OUTPUT_STREAM: SQLSMALLINT = 16;

/// Maximum number of rows the host requests in one result `Page`.
///
/// Bulk reads are host-driven: the sidecar returns at most this many rows per
/// page and reports `has_more`; `SQLFetch` requests the next page only when the
/// cursor reaches the end of the buffered one.
pub const PAGE_SIZE: u32 = 100;

/// Row status values `SQLFetch` writes into the `SQL_ATTR_ROW_STATUS_PTR`
/// array. The values match the Windows SDK (`um/sqlext.h`).
pub const SQL_ROW_SUCCESS: SQLUSMALLINT = 0;
pub const SQL_ROW_SUCCESS_WITH_INFO: SQLUSMALLINT = 6;
pub const SQL_ROW_ERROR: SQLUSMALLINT = 5;
pub const SQL_ROW_NOROW: SQLUSMALLINT = 3;
pub const SQL_ROW_UPDATED: SQLUSMALLINT = 2;
pub const SQL_ROW_DELETED: SQLUSMALLINT = 1;
pub const SQL_ROW_ADDED: SQLUSMALLINT = 4;

/// `SQLSetPos` operations (ADR 0010 decision 13).
pub const SQL_POSITION: SQLUSMALLINT = 0;
pub const SQL_REFRESH: SQLUSMALLINT = 1;
pub const SQL_UPDATE: SQLUSMALLINT = 2;
pub const SQL_DELETE: SQLUSMALLINT = 3;
/// Deprecated for ODBC 3.x and deferred to `SQLBulkOperations`; this host
/// answers `HYC00`.
pub const SQL_ADD: SQLUSMALLINT = 4;

/// `SQLSetPos` lock types. `SQL_LOCK_EXCLUSIVE` and `SQL_LOCK_UNLOCK` are
/// unadvertised and answer `HYC00`; `SQL_LOCK_NO_CHANGE` is the supported one.
pub const SQL_LOCK_NO_CHANGE: SQLUSMALLINT = 0;
pub const SQL_LOCK_EXCLUSIVE: SQLUSMALLINT = 1;
pub const SQL_LOCK_UNLOCK: SQLUSMALLINT = 2;

/// The `SQLSetPos` UPDATE length/indicator value that omits a bound column.
pub const SQL_COLUMN_IGNORE: SQLLEN = -3;

/// `SQLGetInfo` information types implemented by the host and the sidecar.
///
/// `SQL_MAX_CONCURRENT_ACTIVITIES` and its ODBC 2.0 alias
/// `SQL_ACTIVE_STATEMENTS` share one value (roadmap D17).
pub const SQL_MAX_CONCURRENT_ACTIVITIES: SQLUSMALLINT = 1;
pub const SQL_ACTIVE_STATEMENTS: SQLUSMALLINT = 1;
pub const SQL_MAX_DRIVER_CONNECTIONS: SQLUSMALLINT = 0;
pub const SQL_DRIVER_HDBC: SQLUSMALLINT = 3;
pub const SQL_DRIVER_NAME: SQLUSMALLINT = 6;
pub const SQL_DRIVER_VER: SQLUSMALLINT = 7;
pub const SQL_ODBC_VER: SQLUSMALLINT = 10;
pub const SQL_ROW_UPDATES: SQLUSMALLINT = 11;
pub const SQL_SEARCH_PATTERN_ESCAPE: SQLUSMALLINT = 14;
pub const SQL_DBMS_NAME: SQLUSMALLINT = 17;
pub const SQL_DBMS_VER: SQLUSMALLINT = 18;
pub const SQL_CURSOR_COMMIT_BEHAVIOR: SQLUSMALLINT = 23;
pub const SQL_CURSOR_ROLLBACK_BEHAVIOR: SQLUSMALLINT = 24;
pub const SQL_SCROLL_CONCURRENCY: SQLUSMALLINT = 43;
pub const SQL_SCROLL_OPTIONS: SQLUSMALLINT = 44;
pub const SQL_STATIC_SENSITIVITY: SQLUSMALLINT = 83;
pub const SQL_FETCH_DIRECTION: SQLUSMALLINT = 8;
pub const SQL_DYNAMIC_CURSOR_ATTRIBUTES1: SQLUSMALLINT = 144;
pub const SQL_DYNAMIC_CURSOR_ATTRIBUTES2: SQLUSMALLINT = 145;
pub const SQL_FORWARD_ONLY_CURSOR_ATTRIBUTES1: SQLUSMALLINT = 146;
pub const SQL_FORWARD_ONLY_CURSOR_ATTRIBUTES2: SQLUSMALLINT = 147;
pub const SQL_KEYSET_CURSOR_ATTRIBUTES1: SQLUSMALLINT = 150;
pub const SQL_KEYSET_CURSOR_ATTRIBUTES2: SQLUSMALLINT = 151;
pub const SQL_STATIC_CURSOR_ATTRIBUTES1: SQLUSMALLINT = 167;
pub const SQL_STATIC_CURSOR_ATTRIBUTES2: SQLUSMALLINT = 168;
pub const SQL_STRING_FUNCTIONS: SQLUSMALLINT = 50;
pub const SQL_DRIVER_ODBC_VER: SQLUSMALLINT = 77;
pub const SQL_GETDATA_EXTENSIONS: SQLUSMALLINT = 81;
pub const SQL_ASYNC_MODE: SQLUSMALLINT = 10021;

/// Information type range boundaries from `um/sql.h`: the ODBC-reserved low
/// block runs through `SQL_INFO_DRIVER_START - 1`, and the driver-specific low
/// block starts at `SQL_INFO_DRIVER_START`.
pub const SQL_INFO_FIRST: SQLUSMALLINT = 0;
pub const SQL_INFO_LAST: SQLUSMALLINT = 114;
pub const SQL_INFO_DRIVER_START: SQLUSMALLINT = 1000;

/// `SQL_GETDATA_EXTENSIONS` bits the host implements: an `SQLGetData` call may
/// read any result column in any order.
pub const SQL_GD_ANY_COLUMN: SQLUINTEGER = 0x1;
pub const SQL_GD_ANY_ORDER: SQLUINTEGER = 0x2;
