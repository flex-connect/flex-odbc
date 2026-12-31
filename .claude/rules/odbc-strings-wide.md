---
paths:
  - "sdk/src/odbc/ffi/strings.rs"
  - "sdk/src/odbc/ffi/common.rs"
  - "sdk/src/odbc/ffi/connection.rs"
  - "sdk/src/odbc/ffi/diagnostics.rs"
  - "sdk/src/odbc/ffi/catalog.rs"
  - "sdk/src/odbc/ffi/statement/exec.rs"
  - "sdk/src/odbc/ffi/statement/fetch.rs"
  - "sdk/src/odbc/ffi/statement/catalog.rs"
  - "sdk/src/odbc/ffi/statement/descriptor.rs"
  - "sdk/src/odbc/ffi/statement/attributes.rs"
  - "sdk/src/odbc/convert/**"
  - "sdk/src/odbc/convert/**/*"
  - "sdk/abi-tests/**"
  - "sdk/abi-tests/**/*"
  - "docs/test-specs/**"
  - "docs/test-specs/**/*"
  - "tools/sqlserver-baseline/**"
  - "tools/sqlserver-baseline/**/*"
---

## ODBC strings and wide forms

**ANSI and wide (Unicode) are both requirements, in two independent places.**
Entrypoint width: every character-bearing export needs an ANSI (`SQL...`) and a
wide (`SQL...W`) form; wide arguments and `BufferLength`/`TextLength` count
`SQLWCHAR` units except where the reference counts bytes —
`SQLColAttributeW`, `SQLGetInfoW`, and `SQLGetDiagFieldW`'s
`BufferLength`/`StringLengthPtr`, and the connection attribute forms'
`SQLSetConnectAttrW.StringLength` /
`SQLGetConnectAttrW.BufferLength`/`StringLengthPtr` (see the per-function
bullets) — ANSI counts bytes in the active code
page, and functions that
take only handles or numerics (`SQLAllocHandle`, `SQLFreeHandle`, `SQLFetch`,
`SQLRowCount`, `SQLNumResultCols`, `SQLSetEnvAttr`) have no wide form. C target
type: `SQLGetData` and `SQLBindCol` (and later `SQLBindParameter`) must accept
`SQL_C_WCHAR` as well as `SQL_C_CHAR`, independent of entrypoint width. Do not
rely on the Driver Manager for either: its ANSI/Unicode thunking converts
through `CP_ACP` (lossy), differs by DM version, does not exist for direct-FFI
callers (the ABI tests and the harness call the DLL directly), and never
converts `SQL_C_CHAR`/`SQL_C_WCHAR` result buffers. `SQLWCHAR` is 16-bit on
Windows and 32-bit on unixODBC. The ANSI `SQLGetData` and `SQLBindCol` accept
`SQL_C_WCHAR` as a C target; thirty-one wide entrypoints are implemented
(`SQLDriverConnectW`, `SQLBrowseConnectW`, `SQLConnectW`, `SQLExecDirectW`,
`SQLPrepareW`, `SQLSetCursorNameW`, `SQLGetCursorNameW`, `SQLNativeSqlW`, `SQLGetDiagRecW`,
`SQLGetDiagFieldW`, `SQLDescribeColW`, `SQLColAttributeW`, `SQLGetInfoW`,
`SQLGetTypeInfoW`, `SQLTablesW`, `SQLColumnsW`, `SQLColumnPrivilegesW`,
`SQLPrimaryKeysW`, `SQLForeignKeysW`, `SQLSpecialColumnsW`, `SQLStatisticsW`,
`SQLProceduresW`, `SQLProcedureColumnsW`, `SQLTablePrivilegesW`,
`SQLGetDescFieldW`, `SQLGetDescRecW`, `SQLSetDescFieldW`,
`SQLSetConnectAttrW`, `SQLGetConnectAttrW`, `SQLSetStmtAttrW`, and
`SQLGetStmtAttrW`). The reference's wide list is complete except where it
defines no wide form (`SQLSetDescRec`).

