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
pub mod handles;
pub mod result_set;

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

/// `SQLDescribeCol` nullability (`SQL_DESC_NULLABLE`).
pub const SQL_NO_NULLS: SQLSMALLINT = 0;
pub const SQL_NULLABLE: SQLSMALLINT = 1;

/// `StrLen_or_IndPtr` value for NULL data.
pub const SQL_NULL_DATA: SQLLEN = -1;

/// Maximum number of rows the host requests in one result `Page`.
///
/// Bulk reads are host-driven: the sidecar returns at most this many rows per
/// page and reports `has_more`; `SQLFetch` requests the next page only when the
/// cursor reaches the end of the buffered one.
pub const PAGE_SIZE: u32 = 100;
