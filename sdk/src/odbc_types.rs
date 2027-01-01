//! ODBC C type aliases and constants shared by the ODBC core and the neutral
//! modules (`config`, `oauth`, `trace`).
//!
//! `odbc-sys` is deliberately not used: it is built for applications that link
//! the Driver Manager and carries `odbc32` link metadata, while a driver DLL
//! must not import the Driver Manager. We only need a handful of aliases.

// The ODBC C type names are fixed by the ABI. When the module is not publicly
// reachable (the default build), Clippy no longer treats them as exported API
// and would suggest renaming them.
#![cfg_attr(not(feature = "sdk-internals"), allow(clippy::upper_case_acronyms))]

use std::ffi::c_void;

pub type SQLCHAR = u8;
pub type SQLWCHAR = u16;
pub type SQLSMALLINT = i16;
pub type SQLUSMALLINT = u16;
pub type SQLINTEGER = i32;
pub type SQLUINTEGER = u32;
pub type SQLLEN = isize;
pub type SQLULEN = usize;
pub type SQLSETPOSIROW = SQLULEN;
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
/// The asynchronous operation is still executing; poll it with the original
/// function or `SQLCompleteAsync` (reference value 2).
pub const SQL_STILL_EXECUTING: SQLRETURN = 2;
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
/// `SQLSetPos` position/lock bits (standard `um/sqlext.h` values).
pub const SQL_CA1_LOCK_NO_CHANGE: SQLUINTEGER = 0x40;
pub const SQL_CA1_LOCK_EXCLUSIVE: SQLUINTEGER = 0x80;
pub const SQL_CA1_LOCK_UNLOCK: SQLUINTEGER = 0x100;
pub const SQL_CA1_POS_POSITION: SQLUINTEGER = 0x200;
pub const SQL_CA1_POS_UPDATE: SQLUINTEGER = 0x400;
pub const SQL_CA1_POS_DELETE: SQLUINTEGER = 0x800;
pub const SQL_CA1_POS_REFRESH: SQLUINTEGER = 0x1000;
/// `SQLBulkOperations` static-cursor capability bits (ADR 0040 decision 1).
pub const SQL_CA1_BULK_ADD: SQLUINTEGER = 0x0001_0000;
pub const SQL_CA1_BULK_UPDATE_BY_BOOKMARK: SQLUINTEGER = 0x0002_0000;
pub const SQL_CA1_BULK_DELETE_BY_BOOKMARK: SQLUINTEGER = 0x0004_0000;
pub const SQL_CA1_BULK_FETCH_BY_BOOKMARK: SQLUINTEGER = 0x0008_0000;
pub const SQL_CA2_READ_ONLY_CONCURRENCY: SQLUINTEGER = 0x1;
pub const SQL_CA2_LOCK_CONCURRENCY: SQLUINTEGER = 0x2;
pub const SQL_CA2_SENSITIVITY_ADDITIONS: SQLUINTEGER = 0x10;
pub const SQL_CA2_SENSITIVITY_DELETIONS: SQLUINTEGER = 0x20;
pub const SQL_CA2_SENSITIVITY_UPDATES: SQLUINTEGER = 0x40;
pub const SQL_CA2_MAX_ROWS_SELECT: SQLUINTEGER = 0x80;
pub const SQL_CA2_MAX_ROWS_CATALOG: SQLUINTEGER = 0x800;
pub const SQL_CA2_CRC_EXACT: SQLUINTEGER = 0x2000;
pub const SQL_CA2_CRC_APPROXIMATE: SQLUINTEGER = 0x4000;
/// `SQL_STATIC_SENSITIVITY` obsolete ODBC 2.x bitmask (`um/sqlext.h`).
pub const SQL_SS_ADDITIONS: SQLUINTEGER = 0x1;
pub const SQL_SS_DELETIONS: SQLUINTEGER = 0x2;
pub const SQL_SS_UPDATES: SQLUINTEGER = 0x4;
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
/// The interval leading precision for a record field; shares identifier 26
/// with the header `SQL_DESC_ROWS_PROCESSED_PTR`.
pub const SQL_DESC_DATETIME_INTERVAL_PRECISION: SQLUSMALLINT = 26;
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
/// The unknown parameter type and the ODBC 3.8 streamed parameter kinds.
pub const SQL_PARAM_TYPE_UNKNOWN: SQLSMALLINT = 0;
pub const SQL_PARAM_INPUT_OUTPUT_STREAM: SQLSMALLINT = 8;
pub const SQL_PARAM_OUTPUT_STREAM: SQLSMALLINT = 16;

/// `SQLParamData` return code meaning a streamed output parameter is
/// available to read with `SQLGetData`.
pub const SQL_PARAM_DATA_AVAILABLE: SQLRETURN = 101;

/// Maximum number of rows the host requests in one result `Page`.
///
/// Bulk reads are host-driven: the sidecar returns at most this many rows per
/// page and reports `has_more`; `SQLFetch` requests the next page only when the
/// cursor reaches the end of the buffered one.
pub const PAGE_SIZE: u32 = 500;

/// The byte budget every page-carrying host request carries.
///
/// The sidecar stops a page at whichever bound comes first: the row count or
/// the encoded `Page` length. A page is requested only when the buffered one
/// reports `has_more`, so this bound keeps one reply well inside the 64 MiB
/// transport message limit even when rows are large.
pub const HOST_PAGE_BYTES: u32 = 4_194_304;

/// Row status values `SQLFetch` writes into the `SQL_ATTR_ROW_STATUS_PTR`
/// array. The values match the Windows SDK (`um/sqlext.h`).
pub const SQL_ROW_SUCCESS: SQLUSMALLINT = 0;
pub const SQL_ROW_SUCCESS_WITH_INFO: SQLUSMALLINT = 6;
pub const SQL_ROW_ERROR: SQLUSMALLINT = 5;
pub const SQL_ROW_NOROW: SQLUSMALLINT = 3;
pub const SQL_ROW_UPDATED: SQLUSMALLINT = 2;
pub const SQL_ROW_DELETED: SQLUSMALLINT = 1;
pub const SQL_ROW_ADDED: SQLUSMALLINT = 4;

/// `SQL_DIAG_ROW_NUMBER` / `SQL_DIAG_COLUMN_NUMBER` values meaning the row or
/// column is unknown (ADR 0029 decision 4 per-row diagnostics).
pub const SQL_ROW_NUMBER_UNKNOWN: SQLLEN = -2;
pub const SQL_COLUMN_NUMBER_UNKNOWN: SQLINTEGER = -2;

/// Parameter status array values (`SQL_ATTR_PARAM_STATUS_PTR`, ADR 0029 decision 4).
pub const SQL_PARAM_SUCCESS: SQLUSMALLINT = 0;
pub const SQL_PARAM_SUCCESS_WITH_INFO: SQLUSMALLINT = 1;
pub const SQL_PARAM_ERROR: SQLUSMALLINT = 2;
pub const SQL_PARAM_UNUSED: SQLUSMALLINT = 3;
pub const SQL_PARAM_DIAG_UNAVAILABLE: SQLUSMALLINT = 4;

/// Parameter operation array values (`SQL_ATTR_PARAM_OPERATION_PTR`, ADR 0029 decision 2).
pub const SQL_PARAM_PROCEED: SQLUSMALLINT = 0;
pub const SQL_PARAM_IGNORE: SQLUSMALLINT = 1;
/// Column-wise parameter binding (`SQL_ATTR_PARAM_BIND_TYPE`, ADR 0029 decision 1).
pub const SQL_PARAM_BIND_BY_COLUMN: SQLULEN = 0;

/// `SQLGetInfo` `SQL_PARAM_ARRAY_ROW_COUNTS` values (ADR 0029 decision 6).
pub const SQL_PARC_BATCH: SQLUINTEGER = 1;
pub const SQL_PARC_NO_BATCH: SQLUINTEGER = 2;
/// `SQLGetInfo` `SQL_PARAM_ARRAY_SELECTS` values (ADR 0029 decision 6).
pub const SQL_PAS_BATCH: SQLUINTEGER = 1;
pub const SQL_PAS_NO_BATCH: SQLUINTEGER = 2;
pub const SQL_PAS_NO_SELECT: SQLUINTEGER = 3;

/// `SQLSetPos` operations (ADR 0010 decision 13, ADR 0040 decision 1).
pub const SQL_POSITION: SQLUSMALLINT = 0;
pub const SQL_REFRESH: SQLUSMALLINT = 1;
pub const SQL_UPDATE: SQLUSMALLINT = 2;
pub const SQL_DELETE: SQLUSMALLINT = 3;
/// `SQLSetPos(SQL_ADD)` is the ODBC 3.x compatibility alias for
/// `SQLBulkOperations(SQL_ADD)` (ADR 0040 decision 1).
pub const SQL_ADD: SQLUSMALLINT = 4;
/// `SQLBulkOperations` operations beyond `SQL_ADD`.
pub const SQL_UPDATE_BY_BOOKMARK: SQLUSMALLINT = 5;
pub const SQL_DELETE_BY_BOOKMARK: SQLUSMALLINT = 6;
pub const SQL_FETCH_BY_BOOKMARK: SQLUSMALLINT = 7;

/// Row operation array values (`SQL_ATTR_ROW_OPERATION_PTR`, ADR 0040 decision 5).
pub const SQL_ROW_PROCEED: SQLUSMALLINT = 0;
pub const SQL_ROW_IGNORE: SQLUSMALLINT = 1;

/// `SQLSetPos` lock types. `SQL_LOCK_EXCLUSIVE` and `SQL_LOCK_UNLOCK` are
/// unadvertised and answer `HYC00`; `SQL_LOCK_NO_CHANGE` is the supported one.
pub const SQL_LOCK_NO_CHANGE: SQLUSMALLINT = 0;
pub const SQL_LOCK_EXCLUSIVE: SQLUSMALLINT = 1;
pub const SQL_LOCK_UNLOCK: SQLUSMALLINT = 2;

/// The `SQLSetPos`/`SQLBulkOperations` length/indicator value that omits a
/// bound column. `sqlext.h` defines `SQL_IGNORE (-6)` and
/// `SQL_COLUMN_IGNORE SQL_IGNORE` (ODBCVER >= 0x0300).
pub const SQL_COLUMN_IGNORE: SQLLEN = -6;

/// `SQLGetInfo` information types implemented by the host and the sidecar.
///
/// `SQL_MAX_CONCURRENT_ACTIVITIES` and its ODBC 2.0 alias
/// `SQL_ACTIVE_STATEMENTS` share one value (ADR 0045 D17).
pub const SQL_MAX_CONCURRENT_ACTIVITIES: SQLUSMALLINT = 1;
pub const SQL_ACTIVE_STATEMENTS: SQLUSMALLINT = 1;
pub const SQL_DATA_SOURCE_NAME: SQLUSMALLINT = 2;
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
pub const SQL_TXN_CAPABLE: SQLUSMALLINT = 46;
pub const SQL_USER_NAME: SQLUSMALLINT = 47;
pub const SQL_DRIVER_ODBC_VER: SQLUSMALLINT = 77;
pub const SQL_GETDATA_EXTENSIONS: SQLUSMALLINT = 81;
pub const SQL_ASYNC_MODE: SQLUSMALLINT = 10021;
/// The `SQL_ASYNC_MODE` `SQLGetInfo` values.
pub const SQL_AM_NONE: SQLUINTEGER = 0;
pub const SQL_AM_CONNECTION: SQLUINTEGER = 1;
pub const SQL_AM_STATEMENT: SQLUINTEGER = 2;

/// Capability information types the host answers from its ANSI-sidecar
/// capability defaults. The ids are the Windows SDK `um/sql.h`/`um/sqlext.h`
/// values; the host values live in `info::get_info`.
pub const SQL_MAX_CATALOG_NAME_LEN: SQLUSMALLINT = 34;
pub const SQL_MAX_SCHEMA_NAME_LEN: SQLUSMALLINT = 32;
pub const SQL_MAX_TABLE_NAME_LEN: SQLUSMALLINT = 35;
pub const SQL_MAX_COLUMN_NAME_LEN: SQLUSMALLINT = 30;
pub const SQL_MAX_COLUMNS_IN_GROUP_BY: SQLUSMALLINT = 97;
pub const SQL_MAX_COLUMNS_IN_ORDER_BY: SQLUSMALLINT = 99;
pub const SQL_MAX_COLUMNS_IN_SELECT: SQLUSMALLINT = 100;
pub const SQL_MAX_IDENTIFIER_LEN: SQLUSMALLINT = 10005;
pub const SQL_GROUP_BY: SQLUSMALLINT = 88;
pub const SQL_COLUMN_ALIAS: SQLUSMALLINT = 87;
pub const SQL_IDENTIFIER_QUOTE_CHAR: SQLUSMALLINT = 29;
pub const SQL_OJ_CAPABILITIES: SQLUSMALLINT = 115;
pub const SQL_SQL92_RELATIONAL_JOIN_OPERATORS: SQLUSMALLINT = 161;
pub const SQL_SQL92_VALUE_EXPRESSIONS: SQLUSMALLINT = 165;
pub const SQL_CONVERT_FUNCTIONS: SQLUSMALLINT = 48;
pub const SQL_NUMERIC_FUNCTIONS: SQLUSMALLINT = 49;
pub const SQL_SYSTEM_FUNCTIONS: SQLUSMALLINT = 51;
pub const SQL_TIMEDATE_FUNCTIONS: SQLUSMALLINT = 52;
pub const SQL_TIMEDATE_ADD_INTERVALS: SQLUSMALLINT = 109;
pub const SQL_TIMEDATE_DIFF_INTERVALS: SQLUSMALLINT = 110;
pub const SQL_ORDER_BY_COLUMNS_IN_SELECT: SQLUSMALLINT = 90;
pub const SQL_SQL_CONFORMANCE: SQLUSMALLINT = 118;
pub const SQL_ODBC_INTERFACE_CONFORMANCE: SQLUSMALLINT = 152;
/// `SQLGetInfo` parameter-array row-count and select modes (ADR 0029 decision 6).
pub const SQL_PARAM_ARRAY_ROW_COUNTS: SQLUSMALLINT = 153;
pub const SQL_PARAM_ARRAY_SELECTS: SQLUSMALLINT = 154;
pub const SQL_CATALOG_NAME: SQLUSMALLINT = 10003;
pub const SQL_CATALOG_NAME_SEPARATOR: SQLUSMALLINT = 41;
pub const SQL_CATALOG_LOCATION: SQLUSMALLINT = 114;
pub const SQL_CATALOG_USAGE: SQLUSMALLINT = 92;
pub const SQL_SCHEMA_USAGE: SQLUSMALLINT = 91;
pub const SQL_CATALOG_TERM: SQLUSMALLINT = 42;
pub const SQL_SCHEMA_TERM: SQLUSMALLINT = 39;
pub const SQL_TABLE_TERM: SQLUSMALLINT = 45;
pub const SQL_AGGREGATE_FUNCTIONS: SQLUSMALLINT = 169;
pub const SQL_CORRELATION_NAME: SQLUSMALLINT = 74;
pub const SQL_IDENTIFIER_CASE: SQLUSMALLINT = 28;
pub const SQL_QUOTED_IDENTIFIER_CASE: SQLUSMALLINT = 93;
pub const SQL_MULT_RESULT_SETS: SQLUSMALLINT = 36;
pub const SQL_MAX_STATEMENT_LEN: SQLUSMALLINT = 105;
pub const SQL_SQL92_PREDICATES: SQLUSMALLINT = 160;

/// `SQLGetInfo` information types with honest connection-scoped host defaults
/// (compliance finding CMP026-getinfo-types-format-default).
pub const SQL_PROCEDURES: SQLUSMALLINT = 21;
pub const SQL_DEFAULT_TXN_ISOLATION: SQLUSMALLINT = 26;
pub const SQL_EXPRESSIONS_IN_ORDERBY: SQLUSMALLINT = 27;
pub const SQL_OUTER_JOINS: SQLUSMALLINT = 38;
pub const SQL_PROCEDURE_TERM: SQLUSMALLINT = 40;
pub const SQL_TXN_ISOLATION_OPTION: SQLUSMALLINT = 72;
pub const SQL_KEYWORDS: SQLUSMALLINT = 89;
pub const SQL_SUBQUERIES: SQLUSMALLINT = 95;
pub const SQL_UNION: SQLUSMALLINT = 96;
pub const SQL_LIKE_ESCAPE_CLAUSE: SQLUSMALLINT = 113;
pub const SQL_DESCRIBE_PARAMETER: SQLUSMALLINT = 10002;

/// `SQL_SUBQUERIES` bits (um/sqlext.h).
pub const SQL_SQ_COMPARISON: SQLUINTEGER = 0x1;
pub const SQL_SQ_EXISTS: SQLUINTEGER = 0x2;
pub const SQL_SQ_IN: SQLUINTEGER = 0x4;
pub const SQL_SQ_QUANTIFIED: SQLUINTEGER = 0x8;
pub const SQL_SQ_CORRELATED_SUBQUERIES: SQLUINTEGER = 0x10;

/// `SQL_UNION` bits (um/sqlext.h).
pub const SQL_U_UNION: SQLUINTEGER = 0x1;
pub const SQL_U_UNION_ALL: SQLUINTEGER = 0x2;

/// `SQL_AGGREGATE_FUNCTIONS`: every SQL-92 Entry aggregation function and
/// modifier (`AVG | COUNT | MAX | MIN | SUM | DISTINCT | ALL`).
pub const SQL_AF_ALL: SQLUINTEGER = 127;
/// `SQL_CORRELATION_NAME`: correlation names may be any valid name.
pub const SQL_CN_ANY: SQLUSMALLINT = 2;
/// `SQL_IDENTIFIER_CASE`: identifiers are case-insensitive, stored mixed case.
pub const SQL_IC_MIXED: SQLUSMALLINT = 4;
/// `SQL_QUOTED_IDENTIFIER_CASE`: quoted identifiers are case-sensitive.
pub const SQL_IC_SENSITIVE: SQLUSMALLINT = 3;
/// `SQL_SQL92_PREDICATES`: the nine SQL-92 Entry-level predicates
/// (`0x3F07`).
pub const SQL_SQL92_PREDICATES_ENTRY: SQLUINTEGER = 16_135;

/// ODBC 2.0 alias spellings of host-owned information types; each shares its
/// ODBC 3.x id.
pub const SQL_QUALIFIER_TERM: SQLUSMALLINT = SQL_CATALOG_TERM;
pub const SQL_QUALIFIER_LOCATION: SQLUSMALLINT = SQL_CATALOG_LOCATION;
pub const SQL_QUALIFIER_NAME_SEPARATOR: SQLUSMALLINT = SQL_CATALOG_NAME_SEPARATOR;
pub const SQL_QUALIFIER_USAGE: SQLUSMALLINT = SQL_CATALOG_USAGE;

pub const SQL_CONVERT_BIGINT: SQLUSMALLINT = 53;
pub const SQL_CONVERT_BINARY: SQLUSMALLINT = 54;
pub const SQL_CONVERT_BIT: SQLUSMALLINT = 55;
pub const SQL_CONVERT_CHAR: SQLUSMALLINT = 56;
pub const SQL_CONVERT_DATE: SQLUSMALLINT = 57;
pub const SQL_CONVERT_DECIMAL: SQLUSMALLINT = 58;
pub const SQL_CONVERT_DOUBLE: SQLUSMALLINT = 59;
pub const SQL_CONVERT_FLOAT: SQLUSMALLINT = 60;
pub const SQL_CONVERT_INTEGER: SQLUSMALLINT = 61;
pub const SQL_CONVERT_LONGVARCHAR: SQLUSMALLINT = 62;
pub const SQL_CONVERT_NUMERIC: SQLUSMALLINT = 63;
pub const SQL_CONVERT_REAL: SQLUSMALLINT = 64;
pub const SQL_CONVERT_SMALLINT: SQLUSMALLINT = 65;
pub const SQL_CONVERT_TIME: SQLUSMALLINT = 66;
pub const SQL_CONVERT_TIMESTAMP: SQLUSMALLINT = 67;
pub const SQL_CONVERT_TINYINT: SQLUSMALLINT = 68;
pub const SQL_CONVERT_VARBINARY: SQLUSMALLINT = 69;
pub const SQL_CONVERT_VARCHAR: SQLUSMALLINT = 70;
pub const SQL_CONVERT_LONGVARBINARY: SQLUSMALLINT = 71;
pub const SQL_CONVERT_WCHAR: SQLUSMALLINT = 122;
pub const SQL_CONVERT_INTERVAL_DAY_TIME: SQLUSMALLINT = 123;
pub const SQL_CONVERT_INTERVAL_YEAR_MONTH: SQLUSMALLINT = 124;
pub const SQL_CONVERT_WLONGVARCHAR: SQLUSMALLINT = 125;
pub const SQL_CONVERT_WVARCHAR: SQLUSMALLINT = 126;
pub const SQL_CONVERT_GUID: SQLUSMALLINT = 173;

/// Information type range boundaries from `um/sql.h`: the ODBC-reserved low
/// block runs through `SQL_INFO_DRIVER_START - 1`, and the driver-specific low
/// block starts at `SQL_INFO_DRIVER_START`.
pub const SQL_INFO_FIRST: SQLUSMALLINT = 0;
pub const SQL_INFO_LAST: SQLUSMALLINT = 114;
pub const SQL_INFO_DRIVER_START: SQLUSMALLINT = 1000;

/// `SQL_GETDATA_EXTENSIONS` bits the host implements: an `SQLGetData` call may
/// read any result column in any order, and on a scrollable cursor it may read
/// the positioned row of a block rowset (ADR 0010 decision 15).
pub const SQL_GD_ANY_COLUMN: SQLUINTEGER = 0x1;
pub const SQL_GD_ANY_ORDER: SQLUINTEGER = 0x2;
pub const SQL_GD_BLOCK: SQLUINTEGER = 0x4;
pub const SQL_GD_OUTPUT_PARAMS: SQLUINTEGER = 0x10;

/// `SQL_TXN_CAPABLE` values (`SQLUSMALLINT`).
pub const SQL_TC_NONE: SQLUSMALLINT = 0;
pub const SQL_TC_DML: SQLUSMALLINT = 1;
pub const SQL_TC_ALL: SQLUSMALLINT = 2;
pub const SQL_TC_DDL_COMMIT: SQLUSMALLINT = 3;
pub const SQL_TC_DDL_IGNORE: SQLUSMALLINT = 4;

/// `SQL_GROUP_BY` values (`SQLUSMALLINT`).
pub const SQL_GB_NOT_SUPPORTED: SQLUSMALLINT = 0x0;
pub const SQL_GB_GROUP_BY_EQUALS_SELECT: SQLUSMALLINT = 0x1;
pub const SQL_GB_GROUP_BY_CONTAINS_SELECT: SQLUSMALLINT = 0x2;
pub const SQL_GB_NO_RELATION: SQLUSMALLINT = 0x3;
pub const SQL_GB_COLLATE: SQLUSMALLINT = 0x4;

/// `SQL_OJ_CAPABILITIES` bits.
pub const SQL_OJ_LEFT: SQLUINTEGER = 0x1;
pub const SQL_OJ_RIGHT: SQLUINTEGER = 0x2;
pub const SQL_OJ_FULL: SQLUINTEGER = 0x4;
pub const SQL_OJ_NESTED: SQLUINTEGER = 0x8;
pub const SQL_OJ_NOT_ORDERED: SQLUINTEGER = 0x10;
pub const SQL_OJ_INNER: SQLUINTEGER = 0x20;
pub const SQL_OJ_ALL_COMPARISON_OPS: SQLUINTEGER = 0x40;

/// `SQL_SQL92_RELATIONAL_JOIN_OPERATORS` bits.
pub const SQL_SRJO_CORRESPONDING_CLAUSE: SQLUINTEGER = 0x1;
pub const SQL_SRJO_CROSS_JOIN: SQLUINTEGER = 0x2;
pub const SQL_SRJO_EXCEPT_JOIN: SQLUINTEGER = 0x4;
pub const SQL_SRJO_FULL_OUTER_JOIN: SQLUINTEGER = 0x8;
pub const SQL_SRJO_INNER_JOIN: SQLUINTEGER = 0x10;
pub const SQL_SRJO_INTERSECT_JOIN: SQLUINTEGER = 0x20;
pub const SQL_SRJO_LEFT_OUTER_JOIN: SQLUINTEGER = 0x40;
pub const SQL_SRJO_NATURAL_JOIN: SQLUINTEGER = 0x80;
pub const SQL_SRJO_RIGHT_OUTER_JOIN: SQLUINTEGER = 0x100;
pub const SQL_SRJO_UNION_JOIN: SQLUINTEGER = 0x200;

/// `SQL_SQL92_VALUE_EXPRESSIONS` bits.
pub const SQL_SVE_CASE: SQLUINTEGER = 0x1;
pub const SQL_SVE_CAST: SQLUINTEGER = 0x2;
pub const SQL_SVE_COALESCE: SQLUINTEGER = 0x4;
pub const SQL_SVE_NULLIF: SQLUINTEGER = 0x8;

/// `SQL_CONVERT_FUNCTIONS` bits.
pub const SQL_FN_CVT_CONVERT: SQLUINTEGER = 0x1;
pub const SQL_FN_CVT_CAST: SQLUINTEGER = 0x2;

/// `SQL_CONVERT_<target>` bits naming the conversion target types.
pub const SQL_CVT_CHAR: SQLUINTEGER = 0x0000_0001;
pub const SQL_CVT_NUMERIC: SQLUINTEGER = 0x0000_0002;
pub const SQL_CVT_DECIMAL: SQLUINTEGER = 0x0000_0004;
pub const SQL_CVT_INTEGER: SQLUINTEGER = 0x0000_0008;
pub const SQL_CVT_SMALLINT: SQLUINTEGER = 0x0000_0010;
pub const SQL_CVT_FLOAT: SQLUINTEGER = 0x0000_0020;
pub const SQL_CVT_REAL: SQLUINTEGER = 0x0000_0040;
pub const SQL_CVT_DOUBLE: SQLUINTEGER = 0x0000_0080;
pub const SQL_CVT_VARCHAR: SQLUINTEGER = 0x0000_0100;
pub const SQL_CVT_LONGVARCHAR: SQLUINTEGER = 0x0000_0200;
pub const SQL_CVT_BINARY: SQLUINTEGER = 0x0000_0400;
pub const SQL_CVT_VARBINARY: SQLUINTEGER = 0x0000_0800;
pub const SQL_CVT_BIT: SQLUINTEGER = 0x0000_1000;
pub const SQL_CVT_TINYINT: SQLUINTEGER = 0x0000_2000;
pub const SQL_CVT_BIGINT: SQLUINTEGER = 0x0000_4000;
pub const SQL_CVT_DATE: SQLUINTEGER = 0x0000_8000;
pub const SQL_CVT_TIME: SQLUINTEGER = 0x0001_0000;
pub const SQL_CVT_TIMESTAMP: SQLUINTEGER = 0x0002_0000;
pub const SQL_CVT_LONGVARBINARY: SQLUINTEGER = 0x0004_0000;
pub const SQL_CVT_INTERVAL_YEAR_MONTH: SQLUINTEGER = 0x0008_0000;
pub const SQL_CVT_INTERVAL_DAY_TIME: SQLUINTEGER = 0x0010_0000;
pub const SQL_CVT_WCHAR: SQLUINTEGER = 0x0020_0000;
pub const SQL_CVT_WLONGVARCHAR: SQLUINTEGER = 0x0040_0000;
pub const SQL_CVT_WVARCHAR: SQLUINTEGER = 0x0080_0000;
pub const SQL_CVT_GUID: SQLUINTEGER = 0x0100_0000;

/// `SQL_STRING_FUNCTIONS` bits.
pub const SQL_FN_STR_CONCAT: SQLUINTEGER = 0x0000_0001;
pub const SQL_FN_STR_INSERT: SQLUINTEGER = 0x0000_0002;
pub const SQL_FN_STR_LEFT: SQLUINTEGER = 0x0000_0004;
pub const SQL_FN_STR_LTRIM: SQLUINTEGER = 0x0000_0008;
pub const SQL_FN_STR_LENGTH: SQLUINTEGER = 0x0000_0010;
pub const SQL_FN_STR_LOCATE: SQLUINTEGER = 0x0000_0020;
pub const SQL_FN_STR_LCASE: SQLUINTEGER = 0x0000_0040;
pub const SQL_FN_STR_REPEAT: SQLUINTEGER = 0x0000_0080;
pub const SQL_FN_STR_REPLACE: SQLUINTEGER = 0x0000_0100;
pub const SQL_FN_STR_RIGHT: SQLUINTEGER = 0x0000_0200;
pub const SQL_FN_STR_RTRIM: SQLUINTEGER = 0x0000_0400;
pub const SQL_FN_STR_SUBSTRING: SQLUINTEGER = 0x0000_0800;
pub const SQL_FN_STR_UCASE: SQLUINTEGER = 0x0000_1000;
pub const SQL_FN_STR_ASCII: SQLUINTEGER = 0x0000_2000;
pub const SQL_FN_STR_CHAR: SQLUINTEGER = 0x0000_4000;
pub const SQL_FN_STR_DIFFERENCE: SQLUINTEGER = 0x0000_8000;
pub const SQL_FN_STR_LOCATE_2: SQLUINTEGER = 0x0001_0000;
pub const SQL_FN_STR_SOUNDEX: SQLUINTEGER = 0x0002_0000;
pub const SQL_FN_STR_SPACE: SQLUINTEGER = 0x0004_0000;
pub const SQL_FN_STR_BIT_LENGTH: SQLUINTEGER = 0x0008_0000;
pub const SQL_FN_STR_CHAR_LENGTH: SQLUINTEGER = 0x0010_0000;
pub const SQL_FN_STR_CHARACTER_LENGTH: SQLUINTEGER = 0x0020_0000;
pub const SQL_FN_STR_OCTET_LENGTH: SQLUINTEGER = 0x0040_0000;
pub const SQL_FN_STR_POSITION: SQLUINTEGER = 0x0080_0000;

/// `SQL_NUMERIC_FUNCTIONS` bits.
pub const SQL_FN_NUM_ABS: SQLUINTEGER = 0x0000_0001;
pub const SQL_FN_NUM_ACOS: SQLUINTEGER = 0x0000_0002;
pub const SQL_FN_NUM_ASIN: SQLUINTEGER = 0x0000_0004;
pub const SQL_FN_NUM_ATAN: SQLUINTEGER = 0x0000_0008;
pub const SQL_FN_NUM_ATAN2: SQLUINTEGER = 0x0000_0010;
pub const SQL_FN_NUM_CEILING: SQLUINTEGER = 0x0000_0020;
pub const SQL_FN_NUM_COS: SQLUINTEGER = 0x0000_0040;
pub const SQL_FN_NUM_COT: SQLUINTEGER = 0x0000_0080;
pub const SQL_FN_NUM_EXP: SQLUINTEGER = 0x0000_0100;
pub const SQL_FN_NUM_FLOOR: SQLUINTEGER = 0x0000_0200;
pub const SQL_FN_NUM_LOG: SQLUINTEGER = 0x0000_0400;
pub const SQL_FN_NUM_MOD: SQLUINTEGER = 0x0000_0800;
pub const SQL_FN_NUM_SIGN: SQLUINTEGER = 0x0000_1000;
pub const SQL_FN_NUM_SIN: SQLUINTEGER = 0x0000_2000;
pub const SQL_FN_NUM_SQRT: SQLUINTEGER = 0x0000_4000;
pub const SQL_FN_NUM_TAN: SQLUINTEGER = 0x0000_8000;
pub const SQL_FN_NUM_PI: SQLUINTEGER = 0x0001_0000;
pub const SQL_FN_NUM_RAND: SQLUINTEGER = 0x0002_0000;
pub const SQL_FN_NUM_DEGREES: SQLUINTEGER = 0x0004_0000;
pub const SQL_FN_NUM_LOG10: SQLUINTEGER = 0x0008_0000;
pub const SQL_FN_NUM_POWER: SQLUINTEGER = 0x0010_0000;
pub const SQL_FN_NUM_RADIANS: SQLUINTEGER = 0x0020_0000;
pub const SQL_FN_NUM_ROUND: SQLUINTEGER = 0x0040_0000;
pub const SQL_FN_NUM_TRUNCATE: SQLUINTEGER = 0x0080_0000;

/// `SQL_TIMEDATE_FUNCTIONS` bits.
pub const SQL_FN_TD_NOW: SQLUINTEGER = 0x0000_0001;
pub const SQL_FN_TD_CURDATE: SQLUINTEGER = 0x0000_0002;
pub const SQL_FN_TD_DAYOFMONTH: SQLUINTEGER = 0x0000_0004;
pub const SQL_FN_TD_DAYOFWEEK: SQLUINTEGER = 0x0000_0008;
pub const SQL_FN_TD_DAYOFYEAR: SQLUINTEGER = 0x0000_0010;
pub const SQL_FN_TD_MONTH: SQLUINTEGER = 0x0000_0020;
pub const SQL_FN_TD_QUARTER: SQLUINTEGER = 0x0000_0040;
pub const SQL_FN_TD_WEEK: SQLUINTEGER = 0x0000_0080;
pub const SQL_FN_TD_YEAR: SQLUINTEGER = 0x0000_0100;
pub const SQL_FN_TD_CURTIME: SQLUINTEGER = 0x0000_0200;
pub const SQL_FN_TD_HOUR: SQLUINTEGER = 0x0000_0400;
pub const SQL_FN_TD_MINUTE: SQLUINTEGER = 0x0000_0800;
pub const SQL_FN_TD_SECOND: SQLUINTEGER = 0x0000_1000;
pub const SQL_FN_TD_TIMESTAMPADD: SQLUINTEGER = 0x0000_2000;
pub const SQL_FN_TD_TIMESTAMPDIFF: SQLUINTEGER = 0x0000_4000;
pub const SQL_FN_TD_DAYNAME: SQLUINTEGER = 0x0000_8000;
pub const SQL_FN_TD_MONTHNAME: SQLUINTEGER = 0x0001_0000;
pub const SQL_FN_TD_CURRENT_DATE: SQLUINTEGER = 0x0002_0000;
pub const SQL_FN_TD_CURRENT_TIME: SQLUINTEGER = 0x0004_0000;
pub const SQL_FN_TD_CURRENT_TIMESTAMP: SQLUINTEGER = 0x0008_0000;
pub const SQL_FN_TD_EXTRACT: SQLUINTEGER = 0x0010_0000;

/// `SQL_SYSTEM_FUNCTIONS` bits.
pub const SQL_FN_SYS_USERNAME: SQLUINTEGER = 0x1;
pub const SQL_FN_SYS_DBNAME: SQLUINTEGER = 0x2;
pub const SQL_FN_SYS_IFNULL: SQLUINTEGER = 0x4;

/// `SQL_TIMEDATE_ADD_INTERVALS`/`SQL_TIMEDATE_DIFF_INTERVALS` bits.
pub const SQL_FN_TSI_FRAC_SECOND: SQLUINTEGER = 0x0000_0001;
pub const SQL_FN_TSI_SECOND: SQLUINTEGER = 0x0000_0002;
pub const SQL_FN_TSI_MINUTE: SQLUINTEGER = 0x0000_0004;
pub const SQL_FN_TSI_HOUR: SQLUINTEGER = 0x0000_0008;
pub const SQL_FN_TSI_DAY: SQLUINTEGER = 0x0000_0010;
pub const SQL_FN_TSI_WEEK: SQLUINTEGER = 0x0000_0020;
pub const SQL_FN_TSI_MONTH: SQLUINTEGER = 0x0000_0040;
pub const SQL_FN_TSI_QUARTER: SQLUINTEGER = 0x0000_0080;
pub const SQL_FN_TSI_YEAR: SQLUINTEGER = 0x0000_0100;

/// `SQL_SQL_CONFORMANCE` values.
pub const SQL_SC_SQL92_ENTRY: SQLUINTEGER = 0x1;
pub const SQL_SC_FIPS127_2_TRANSITIONAL: SQLUINTEGER = 0x2;
pub const SQL_SC_SQL92_INTERMEDIATE: SQLUINTEGER = 0x4;
pub const SQL_SC_SQL92_FULL: SQLUINTEGER = 0x8;

/// `SQL_ODBC_INTERFACE_CONFORMANCE` values.
pub const SQL_OIC_CORE: SQLUINTEGER = 1;
pub const SQL_OIC_LEVEL1: SQLUINTEGER = 2;
pub const SQL_OIC_LEVEL2: SQLUINTEGER = 3;

/// `SQL_CATALOG_LOCATION` values.
pub const SQL_CL_START: SQLUSMALLINT = 0x1;
pub const SQL_CL_END: SQLUSMALLINT = 0x2;

/// `SQL_CATALOG_USAGE` bits.
pub const SQL_CU_DML_STATEMENTS: SQLUINTEGER = 0x1;
pub const SQL_CU_PROCEDURE_INVOCATION: SQLUINTEGER = 0x2;
pub const SQL_CU_TABLE_DEFINITION: SQLUINTEGER = 0x4;
pub const SQL_CU_INDEX_DEFINITION: SQLUINTEGER = 0x8;
pub const SQL_CU_PRIVILEGE_DEFINITION: SQLUINTEGER = 0x10;

/// `SQL_SCHEMA_USAGE` bits (the same numeric values as `SQL_CU_*`).
pub const SQL_SU_DML_STATEMENTS: SQLUINTEGER = 0x1;
pub const SQL_SU_PROCEDURE_INVOCATION: SQLUINTEGER = 0x2;
pub const SQL_SU_TABLE_DEFINITION: SQLUINTEGER = 0x4;
pub const SQL_SU_INDEX_DEFINITION: SQLUINTEGER = 0x8;
pub const SQL_SU_PRIVILEGE_DEFINITION: SQLUINTEGER = 0x10;

/// The host cap on the fetch rowset size (`SQL_ATTR_ROW_ARRAY_SIZE`, the
/// `SQL_ROWSET_SIZE` alias, and the ARD header `SQL_DESC_ARRAY_SIZE`).
///
/// One fetch writes one `SQLUSMALLINT` row status per rowset element, so this
/// bound keeps that status array at or below 128 KiB. A larger value is
/// `HY024` on the statement-attribute path and `HY092` on the `SQLSetDescField`
/// header write, and leaves the stored size unchanged.
pub(crate) const MAX_ROW_ARRAY_SIZE: usize = 65_535;

/// `SQL_MAX_IDENTIFIER_LEN`: the maximum identifier length this driver
/// declares, in characters. `SQLGetInfo` reports it as a capability value and
/// the ANSI `SQLSetDescField` write of an IPD `SQL_DESC_NAME` enforces it.
pub const MAX_IDENTIFIER_LEN: SQLINTEGER = 128;

/// Headroom reserved inside the 64 MiB gRPC message bound for the envelope,
/// request fields, and the query field's tag/length varint.
pub(crate) const STATEMENT_HEADROOM: usize = 64 * 1024;

/// Upper bound for statement text in bytes: the gRPC message bound minus the
/// envelope headroom. A host limit, not an ODBC rule.
pub(crate) const MAX_STATEMENT_BYTES: usize =
    crate::ipc::grpc::MAX_MESSAGE_SIZE - STATEMENT_HEADROOM;

/// Upper bound for wide statement text in `SQLWCHAR` (16-bit unit) counts.
/// A wide unit is two bytes, so this is the encoding-independent maximum in
/// characters.
pub(crate) const MAX_STATEMENT_UNITS: usize = MAX_STATEMENT_BYTES / 2;
