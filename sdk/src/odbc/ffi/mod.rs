//! The exported ODBC entrypoints.
//!
//! Every function is `extern "system"` (matching `SQL_API`) and wrapped in a
//! panic firewall: a panic must become `SQL_ERROR`, never unwind into the host
//! application (Excel, Access, Power BI, ...).
//!
//! # Safety
//!
//! These are C ABI entrypoints called by an ODBC Driver Manager. Each pointer
//! must be valid for the length supplied with it, output buffers must be
//! writable for the given size, and handles must have come from
//! `SQLAllocHandle`. Invalid handles are reported as `SQL_INVALID_HANDLE`;
//! invalid buffers are the caller's responsibility, as in any ODBC driver.

#![allow(clippy::missing_safety_doc)]

mod allocation;
mod cancel;
mod catalog;
mod common;
mod complete_async;
mod connection;
mod diagnostics;
mod env;
mod statement;
mod strings;
pub(crate) mod trace;

#[cfg(feature = "test-trust-roots")]
mod test_trust;

#[cfg(feature = "test-trust-roots")]
pub use test_trust::{
    FlexOdbcTestClearTrustRoots, FlexOdbcTestFlushTrace, FlexOdbcTestSetTrustRoots,
};

pub use allocation::{SQLAllocHandle, SQLFreeHandle};
#[allow(unused_imports)]
pub(crate) use cancel::cancel_sql_state;
pub use cancel::{SQLCancel, SQLCancelHandle};
pub use complete_async::SQLCompleteAsync;
pub use connection::{
    SQLAllocConnect, SQLBrowseConnect, SQLBrowseConnectW, SQLConnect, SQLConnectW, SQLDisconnect,
    SQLDriverConnect, SQLDriverConnectW, SQLEndTran, SQLFreeConnect, SQLGetConnectAttr,
    SQLGetConnectAttrW, SQLGetFunctions, SQLGetInfo, SQLGetInfoW, SQLNativeSql, SQLNativeSqlW,
    SQLSetConnectAttr, SQLSetConnectAttrW,
};
pub use diagnostics::{SQLGetDiagField, SQLGetDiagFieldW, SQLGetDiagRec, SQLGetDiagRecW};
pub use env::{SQLAllocEnv, SQLFreeEnv, SQLGetEnvAttr, SQLSetEnvAttr};
pub use statement::{
    SQLBindCol, SQLBindParameter, SQLBulkOperations, SQLCloseCursor, SQLColAttribute,
    SQLColAttributeW, SQLColumnPrivileges, SQLColumnPrivilegesW, SQLColumns, SQLColumnsW,
    SQLCopyDesc, SQLDescribeCol, SQLDescribeColW, SQLDescribeParam, SQLExecDirect, SQLExecDirectW,
    SQLExecute, SQLExtendedFetch, SQLFetch, SQLFetchScroll, SQLForeignKeys, SQLForeignKeysW,
    SQLFreeStmt, SQLGetCursorName, SQLGetCursorNameW, SQLGetData, SQLGetDescField,
    SQLGetDescFieldW, SQLGetDescRec, SQLGetDescRecW, SQLGetStmtAttr, SQLGetStmtAttrW,
    SQLGetTypeInfo, SQLGetTypeInfoW, SQLMoreResults, SQLNumParams, SQLNumResultCols, SQLParamData,
    SQLPrepare, SQLPrepareW, SQLPrimaryKeys, SQLPrimaryKeysW, SQLProcedureColumns,
    SQLProcedureColumnsW, SQLProcedures, SQLProceduresW, SQLPutData, SQLRowCount, SQLSetCursorName,
    SQLSetCursorNameW, SQLSetDescField, SQLSetDescFieldW, SQLSetDescRec, SQLSetPos, SQLSetStmtAttr,
    SQLSetStmtAttrW, SQLSpecialColumns, SQLSpecialColumnsW, SQLStatistics, SQLStatisticsW,
    SQLTablePrivileges, SQLTablePrivilegesW, SQLTables, SQLTablesW,
};
