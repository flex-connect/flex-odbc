//! ODBC C types and constants, hand-rolled.
//!
//! `odbc-sys` is deliberately not used: it is built for applications that link
//! the Driver Manager and carries `odbc32` link metadata, while a driver DLL
//! must not import the Driver Manager. We only need a handful of aliases.

use std::ffi::c_void;

pub mod convert;
pub mod descriptor;
pub mod diag;
pub mod ffi;
pub mod functions;
pub mod handles;
pub mod info;
pub mod parameters;
pub mod result_set;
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

/// A negative length meaning "the string is null-terminated".
pub const SQL_NTS: SQLSMALLINT = -3;

pub const SQL_HANDLE_ENV: SQLSMALLINT = 1;
pub const SQL_HANDLE_DBC: SQLSMALLINT = 2;
pub const SQL_HANDLE_STMT: SQLSMALLINT = 3;
pub const SQL_HANDLE_DESC: SQLSMALLINT = 4;

pub const SQL_OV_ODBC2: SQLINTEGER = 2;
pub const SQL_OV_ODBC3: SQLINTEGER = 3;
pub const SQL_ATTR_ODBC_VERSION: SQLINTEGER = 200;

pub const SQL_DRIVER_NOPROMPT: SQLUSMALLINT = 0;
pub const SQL_DRIVER_COMPLETE: SQLUSMALLINT = 1;
pub const SQL_DRIVER_PROMPT: SQLUSMALLINT = 2;
pub const SQL_DRIVER_COMPLETE_REQUIRED: SQLUSMALLINT = 3;

/// C target type for character data (`SQLGetData`).
pub use convert::SQL_C_CHAR;

/// `SQLFreeStmt` options.
pub const SQL_CLOSE: SQLUSMALLINT = 0;
pub const SQL_DROP: SQLUSMALLINT = 1;
pub const SQL_UNBIND: SQLUSMALLINT = 2;
pub const SQL_RESET_PARAMS: SQLUSMALLINT = 3;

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
pub const SQL_DESC_PRECISION: SQLUSMALLINT = 1005;
pub const SQL_DESC_SCALE: SQLUSMALLINT = 1006;
pub const SQL_DESC_NULLABLE: SQLUSMALLINT = 1008;
pub const SQL_DESC_UNNAMED: SQLUSMALLINT = 1012;
pub const SQL_DESC_OCTET_LENGTH: SQLUSMALLINT = 1013;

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

/// `SQLGetInfo` information types implemented by the host and the sidecar.
///
/// `SQL_MAX_CONCURRENT_ACTIVITIES` and its ODBC 2.0 alias
/// `SQL_ACTIVE_STATEMENTS` share one value (roadmap D17).
pub const SQL_MAX_CONCURRENT_ACTIVITIES: SQLUSMALLINT = 1;
pub const SQL_ACTIVE_STATEMENTS: SQLUSMALLINT = 1;
pub const SQL_DRIVER_NAME: SQLUSMALLINT = 6;
pub const SQL_DRIVER_VER: SQLUSMALLINT = 7;
pub const SQL_DBMS_NAME: SQLUSMALLINT = 17;
pub const SQL_DBMS_VER: SQLUSMALLINT = 18;
pub const SQL_DRIVER_ODBC_VER: SQLUSMALLINT = 77;
pub const SQL_GETDATA_EXTENSIONS: SQLUSMALLINT = 81;

/// `SQL_GETDATA_EXTENSIONS` bits the host implements: an `SQLGetData` call may
/// read any result column in any order.
pub const SQL_GD_ANY_COLUMN: SQLUINTEGER = 0x1;
pub const SQL_GD_ANY_ORDER: SQLUINTEGER = 0x2;
