# SQLColumnPrivileges (Phase 5)

## Reference

- [SQLColumnPrivileges function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlcolumnprivileges-function?view=sql-server-ver17)
  — syntax, the nine arguments (four names and four lengths), the
  CatalogName/SchemaName/TableName literal and ColumnName pattern distinction,
  the required TableName, the `SQL_ATTR_METADATA_ID` rules, the 8-column result
  set, and the ordering rule.
- [Arguments in Catalog Functions](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/arguments-in-catalog-functions?view=sql-server-ver17)
  — `SQL_ATTR_METADATA_ID` `SQL_FALSE` (the default) makes these ordinary
  argument values; `SQL_TRUE` makes all four identifier arguments.
- `um/sql.h` and `um/sqlext.h` (Windows SDK 10.0.26100.0) — `SQL_NTS` (-3) and
  the ANSI entrypoint signature.

ANSI `SQLColumnPrivileges` only. `SQLColumnPrivilegesW` is a **separate later
Phase 5 PR** (it is the remaining reference W-list entry) and is out of scope
for this slice; this fixture adds no wide export or wide scenario. It is the
prerequisite for that wide form under D18.

## Reference digest

Verbatim from the page above. Do not paraphrase.

### Syntax

```cpp
SQLRETURN SQLColumnPrivileges(
     SQLHSTMT      StatementHandle,
     SQLCHAR *     CatalogName,
     SQLSMALLINT   NameLength1,
     SQLCHAR *     SchemaName,
     SQLSMALLINT   NameLength2,
     SQLCHAR *     TableName,
     SQLSMALLINT   NameLength3,
     SQLCHAR *     ColumnName,
     SQLSMALLINT   NameLength4);
```

### Arguments

*StatementHandle* [Input] Statement handle.

*CatalogName* [Input] Catalog name. If a driver supports names for some
catalogs but not for others, such as when the driver retrieves data from
different DBMSs, an empty string ("") denotes those catalogs that do not have
names. *CatalogName* cannot contain a string search pattern.

If the SQL_ATTR_METADATA_ID statement attribute is set to SQL_TRUE,
*CatalogName* is treated as an identifier and its case is not significant. If
it is SQL_FALSE, *CatalogName* is an ordinary argument; it is treated literally,
and its case is significant. For more information, see [Arguments in Catalog
Functions](../develop-app/arguments-in-catalog-functions).

*NameLength1* [Input] Length in characters of \**CatalogName*.

*SchemaName* [Input] Schema name. If a driver supports schemas for some tables
but not for others, such as when the driver retrieves data from different DBMSs,
an empty string ("") denotes those tables that do not have schemas. *SchemaName*
cannot contain a string search pattern.

If the SQL_ATTR_METADATA_ID statement attribute is set to SQL_TRUE,
*SchemaName* is treated as an identifier. If it is SQL_FALSE, *SchemaName* is an
ordinary argument; it is treated literally, and its case is significant.

*NameLength2* [Input] Length in characters of \**SchemaName*.

*TableName* [Input] Table name. This argument cannot be a null pointer.
*TableName* cannot contain a string search pattern.

If the SQL_ATTR_METADATA_ID statement attribute is set to SQL_TRUE,
*TableName* is treated as an identifier and its case is not significant. If it
is SQL_FALSE, *TableName* is an ordinary argument; it is treated literally, and
its case is significant.

*NameLength3* [Input] Length in characters of \**TableName*.

*ColumnName* [Input] String search pattern for column names.

If the SQL_ATTR_METADATA_ID statement attribute is set to SQL_TRUE,
*ColumnName* is treated as an identifier and its case is not significant. If it
is SQL_FALSE, *ColumnName* is a pattern value argument; it is treated literally,
and its case is significant.

*NameLength4* [Input] Length in characters of \**ColumnName*.

### Returns

SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_STILL_EXECUTING, SQL_ERROR, or
SQL_INVALID_HANDLE.

### SQLSTATE (Diagnostics)

When **SQLColumnPrivileges** returns SQL_ERROR or SQL_SUCCESS_WITH_INFO, an
associated SQLSTATE value may be obtained by calling **SQLGetDiagRec** with a
*HandleType* of SQL_HANDLE_STMT and a *Handle* of *StatementHandle*. The
following table lists the SQLSTATE values commonly returned by
**SQLColumnPrivileges** and explains each one in the context of this function;
the notation "(DM)" precedes the descriptions of SQLSTATEs returned by the
Driver Manager. The return code associated with each SQLSTATE value is
SQL_ERROR, unless noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| 24000 | Invalid cursor state | A cursor was open on the *StatementHandle,* and **SQLFetch** or **SQLFetchScroll** had been called. This error is returned by the Driver Manager if **SQLFetch** or **SQLFetchScroll** has not returned SQL_NO_DATA, and is returned by the driver if **SQLFetch** or **SQLFetchScroll** has returned SQL_NO_DATA. A cursor was open on the *StatementHandle*, but **SQLFetch** or **SQLFetchScroll** had not been called. |
| 40001 | Serialization failure | The transaction was rolled back due to a resource deadlock with another transaction. |
| 40003 | Statement completion unknown | The associated connection failed during the execution of this function, and the state of the transaction cannot be determined. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
| HY008 | Operation canceled | Asynchronous processing was enabled for the *StatementHandle*. The function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle*. Then the function was called again on the *StatementHandle*. The function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle* from a different thread in a multithread application. |
| HY009 | Invalid use of null pointer | The *TableName* argument was a null pointer. The SQL_ATTR_METADATA_ID statement attribute was set to SQL_TRUE, the *CatalogName* argument was a null pointer, and the SQL_CATALOG_NAME *InfoType* returns that catalog names are supported. (DM) The SQL_ATTR_METADATA_ID statement attribute was set to SQL_TRUE, and the *SchemaName* or *ColumnName* argument was a null pointer. |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. This asynchronous function was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** was called for the *StatementHandle* and returned SQL_PARAM_DATA_AVAILABLE. This function was called before data was retrieved for all streamed parameters. (DM) An asynchronously executing function (not this one) was called for the *StatementHandle* and was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for the *StatementHandle* and returned SQL_NEED_DATA. This function was called before data was sent for all data-at-execution parameters or columns. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY090 | Invalid string or buffer length | (DM) The value of one of the name length arguments was less than 0 but not equal to SQL_NTS. The value of one of the name length arguments exceeded the maximum length value for the corresponding name. (See "Comments.") |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see [SQLEndTran Function](sqlendtran-function). |
| HYC00 | Optional feature not implemented | A catalog name was specified, and the driver or data source does not support catalogs. A schema name was specified, and the driver or data source does not support schemas. A string search pattern was specified for the column name, and the data source does not support search patterns for that argument. The combination of the current settings of the SQL_CONCURRENCY and SQL_CURSOR_TYPE statement attributes was not supported by the driver or data source. The SQL_ATTR_USE_BOOKMARKS statement attribute was set to SQL_UB_VARIABLE, and the SQL_ATTR_CURSOR_TYPE statement attribute was set to a cursor type for which the driver does not support bookmarks. |
| HYT00 | Timeout expired | The query timeout period expired before the data source returned the result set. The timeout period is set through **SQLSetStmtAttr**, SQL_ATTR_QUERY_TIMEOUT. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL_ATTR_CONNECTION_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver associated with the *StatementHandle* does not support the function. |
| IM017 | Polling is disabled in asynchronous notification mode | Whenever the notification model is used, polling is disabled. |
| IM018 | **SQLCompleteAsync** has not been called to complete the previous asynchronous operation on this handle. | If the previous function call on the handle returns SQL_STILL_EXECUTING and if notification mode is enabled, **SQLCompleteAsync** must be called on the handle to do post-processing and complete the operation. |

### Comments (ordering, result set)

**SQLColumnPrivileges** returns the results as a standard result set, ordered by
TABLE_CAT, TABLE_SCHEM, TABLE_NAME, COLUMN_NAME, and PRIVILEGE.

The lengths of VARCHAR columns are not shown in the table; the actual lengths
depend on the data source. To determine the actual lengths of the
CATALOG_NAME, SCHEMA_NAME, TABLE_NAME, and COLUMN_NAME columns, an application
can call **SQLGetInfo** with the SQL_MAX_CATALOG_NAME_LEN,
SQL_MAX_SCHEMA_NAME_LEN, SQL_MAX_TABLE_NAME_LEN, and SQL_MAX_COLUMN_NAME_LEN
options.

The following columns have been renamed for ODBC 3.*x*. The column name changes
do not affect backward compatibility because applications bind by column
number.

| ODBC 2.0 column | ODBC 3.*x*column |
| --- | --- |
| TABLE_QUALIFIER | TABLE_CAT |
| TABLE_OWNER | TABLE_SCHEM |

The following table lists the columns in the result set. Additional columns
beyond column 8 (IS_GRANTABLE) can be defined by the driver. An application
should gain access to driver-specific columns by counting down from the end of
the result set rather than specifying an explicit ordinal position.

| Column name | Column number | Data type | Comments |
| --- | --- | --- | --- |
| TABLE_CAT (ODBC 1.0) | 1 | Varchar | Catalog identifier; NULL if not applicable to the data source. If a driver supports catalogs for some tables but not for others, such as when the driver retrieves data from different DBMSs, it returns an empty string ("") for those tables that do not have catalogs. |
| TABLE_SCHEM (ODBC 1.0) | 2 | Varchar | Schema identifier; NULL if not applicable to the data source. If a driver supports schemas for some tables but not for others, such as when the driver retrieves data from different DBMSs, it returns an empty string ("") for those tables that do not have schemas. |
| TABLE_NAME (ODBC 1.0) | 3 | Varchar not NULL | Table identifier. |
| COLUMN_NAME (ODBC 1.0) | 4 | Varchar not NULL | Column name. The driver returns an empty string for a column that does not have a name. |
| GRANTOR (ODBC 1.0) | 5 | Varchar | Name of the user who granted the privilege; NULL if not applicable to the data source. For all rows in which the value in the GRANTEE column is the owner of the object, the GRANTOR column will be "\_SYSTEM". |
| GRANTEE (ODBC 1.0) | 6 | Varchar not NULL | Name of the user to whom the privilege was granted. |
| PRIVILEGE (ODBC 1.0) | 7 | Varchar not NULL | Identifies the column privilege. May be one of the following (or others supported by the data source when implementation-defined): SELECT: The grantee is permitted to retrieve data for the column. INSERT: The grantee is permitted to provide data for the column in new rows that are inserted into the associated table. UPDATE: The grantee is permitted to update data in the column. REFERENCES: The grantee is permitted to refer to the column within a constraint (for example, a unique, referential, or table check constraint). |
| IS\_GRANTABLE (ODBC 1.0) | 8 | Varchar | Indicates whether the grantee is permitted to grant the privilege to other users; "YES", "NO", or "NULL" if unknown or not applicable to the data source. A privilege is either grantable or not grantable, but not both. The result set returned by **SQLColumnPrivileges** will never contain two rows for which all columns except the IS_GRANTABLE column contain the same value. |

## Scope of this slice

`SQLColumnPrivileges` is **sidecar-backed**, like `SQLTables`/`SQLColumns`/
`SQLPrimaryKeys`/`SQLForeignKeys`/`SQLStatistics`/`SQLProcedures`/
`SQLProcedureColumns`/`SQLTablePrivileges`: the backend owns the catalog, the
host forwards the four names verbatim, and the backend returns the rows. The SQL
Server capture is the oracle only for the call's **shape**: return codes,
`SQLSTATE`s, filter behavior, sequence rules, and the result-set columns. The
captured row values (SQL Server's catalog `flex_odbc_test`, schema `dbo`,
grantor/grantee `dbo`, the privilege names, `IS_GRANTABLE`, and the 28
column-privilege rows for `customers`) are **backend-specific and
reference-only**; no scenario matches `result`, a row value, row order, or a
grant.

### Filter semantics

`SQL_ATTR_METADATA_ID` is supported at statement and connection scope (phase
5; `docs/test-specs/phase-5/sql-attributes.md`) and its default is `SQL_FALSE`;
the baseline never sets it, so the captured scenarios use the default. Under
the effective `SQL_FALSE` (the sidecar resolves statement setting, else
connection setting, else `SQL_FALSE`) all four names are ordinary arguments:

- `CatalogName`, `SchemaName`, and `TableName` are **literal values**, not
  search patterns: `%` and `_` match themselves. A null
  `CatalogName`/`SchemaName` leaves that dimension unconstrained.
- `TableName` is **required**: a null pointer is `HY009`. This is the
  reference's TableName clause, which is not conditioned on `METADATA_ID`.
- `ColumnName` is a **string search pattern**: `%` matches zero or more
  characters and `_` matches one character. A null `ColumnName` leaves the
  column dimension unconstrained; `""` is a valid pattern that matches only the
  empty column name.
- The filters are read left to right; a negative length other than `SQL_NTS`
  is `HY090`.

Under effective `SQL_TRUE`, all four names are **identifier arguments**: a null
pointer is `HY009` (`TableName` in either mode; `CatalogName` because
`SQL_CATALOG_NAME` returns `"Y"`), nondelimited text has trailing spaces
removed and is folded uppercase with case-insensitive matching, a `"`-delimited
string is literal between the delimiters, and `%`/`_` are literal. Those cases
are reference-derived scenarios in `docs/test-specs/phase-5/sql-attributes.md`
(`column_privileges_metadata_id_true_*`) — no capture.

### Result-set columns (reference)

Exactly the reference's 8 columns, in this order: `TABLE_CAT`, `TABLE_SCHEM`,
`TABLE_NAME`, `COLUMN_NAME`, `GRANTOR`, `GRANTEE`, `PRIVILEGE`,
`IS_GRANTABLE`, ordered by `TABLE_CAT`, `TABLE_SCHEM`, `TABLE_NAME`,
`COLUMN_NAME`, `PRIVILEGE`. The SQL Server capture returns the six name columns
as `SQL_WVARCHAR` and `PRIVILEGE`/`IS_GRANTABLE` as `SQL_VARCHAR`; the host
installs the backend's `Result` unchanged (same character family as the
`SQLTablePrivileges` capture; see "Conflicts / pending"). A driver may define
additional columns beyond column 8.

### Host behavior to pin

- A null `TableName` is `SQL_ERROR`/`HY009` (reference driver clause).
- A negative name length other than `SQL_NTS` with a non-null name is
  `HY090` (reference DM).
- An open cursor is `SQL_ERROR`/`24000` checked before any state change; the
  open cursor is not replaced or closed.
- A successful call installs the reply's `Result`/`Page` and opens a cursor,
  clears prepared state (a following `SQLExecute` is `HY010`), and later
  metadata/fetch read the catalog IRD/page.
- A stale or disconnected handle is `SQL_INVALID_HANDLE` (D1); a null handle is
  DM-screened and never reaches the driver.

### Implementation approach (the coder's contract)

- **Wire request.** Add `GetColumnPrivilegesRequest` with `connection_id`,
  `statement_id`, proto3-optional `catalog`/`schema`/`table`/`column`, plus
  `max_rows = PAGE_SIZE` (500). Field presence is the null-pointer distinction
  for each name; a zero-length string stays present and distinct. The envelope
  request entry is `get_column_privileges = 34` (30 is `cancel`, 31 is
  `get_procedures`, 32 is `get_procedure_columns`, 33 is
  `get_table_privileges`).
- **Reply and follow-up pages.** The backend answers with the existing
  `OperationResponse` `Result`/`Page` shape (8 columns, rows ordered by
  `TABLE_CAT, TABLE_SCHEM, TABLE_NAME, COLUMN_NAME, PRIVILEGE`). Later pages
  reuse the existing `fetch` request, keyed by
  `(connection_id, statement_id)`.
- **Host.** Validate the statement handle and connection state, reject a null
  `TableName` with `HY009`, run the `24000` open-cursor gate, reject a negative
  name length (other than `SQL_NTS`) with `HY090`, forward the four filters
  verbatim (no host-side matching), install the returned `Result`/`Page` on the
  statement and open a cursor, and **clear any prepared state**. A
  stale/disconnected statement is `SQL_INVALID_HANDLE`.
- **Errors.** A transport failure is `08S01` with the sidecar shut down; an
  unexpected or malformed reply is `HY000`; a backend rejection is mapped from
  the operation reply.
- **Sample rows.** SQL Server returns four privileges (`INSERT`, `REFERENCES`,
  `SELECT`, `UPDATE`) for each column of `customers`, granted by and to `dbo`
  with `IS_GRANTABLE` `YES` (28 rows for the seven columns). Those values are
  backend-specific and reference-only; the mock sidecar and the CSV samples pin
  their own rows in their own test layers, and this fixture never matches them.

### Capture helper

`tools/sqlserver-baseline/Scenarios/ColumnPrivilegesScenarios.cs`
(`Scenarios.ColumnPrivileges`) is appended to `Catalog.All` after
`Scenarios.TablePrivileges`, keeping the checked-in JSON insertion-only.
`ScenarioContext.GetColumnPrivileges` records each filter's kind in the step
args:

- `catalog`/`schema`/`table`/`column`: `"null"`, `"nts"`, or `"explicit"`.
- `<name>Text`: the ANSI text for the non-null kinds (an empty string is
  recorded as `""`, distinct from a null pointer).
- `<name>Length`: the character count for the `"explicit"` kind only.

On success the helper reads the result set with
`SQLNumResultCols`/`SQLDescribeCol`/`SQLFetch`/`SQLGetData` in the `Run`
customize hook, outside the recorded steps. It stores `columnCount`, the
returned column definitions, the total `rowCount`, and rows whose `TABLE_NAME`
is one of the sample catalog's tables, with the 8 reference fields. Those values
are reference-only and never matched. Scenarios that exercise the cursor pass
`readResult: false`.

## Scenarios

All scenarios live in `tools/sqlserver-baseline/Scenarios/ColumnPrivilegesScenarios.cs`
(`Scenarios.ColumnPrivileges`).

- `sql_column_privileges_all` — null catalog/schema/column, `TableName` `"customers"`: every column privilege for the table with the reference's 8 columns.
- `sql_column_privileges_catalog` — `CatalogName` `"flex_odbc_test"`, null schema/column: the loaded database's column privileges.
- `sql_column_privileges_catalog_no_match` — an unknown catalog: a successful, empty result set.
- `sql_column_privileges_catalog_percent_literal` — `CatalogName` `"fl%"`: a literal value, so `%` matches itself and the result is empty.
- `sql_column_privileges_schema` — `SchemaName` `"dbo"`, null column: the sample schema's column privileges.
- `sql_column_privileges_schema_no_match` — an unknown schema: a successful, empty result set.
- `sql_column_privileges_schema_percent_literal` — `SchemaName` `"d%"`: a literal value, so `%` matches itself and the result is empty.
- `sql_column_privileges_table` — `TableName` `"customers"` (`SQL_NTS`), null column.
- `sql_column_privileges_table_percent_literal` — `TableName` `"custom%"`: a literal value, so `%` matches itself and the result is empty.
- `sql_column_privileges_table_no_match` — an unknown table: a successful, empty result set.
- `sql_column_privileges_column` — `ColumnName` `"name"` (`SQL_NTS`): one column's privileges.
- `sql_column_privileges_column_pattern_percent` — `ColumnName` `"cust%"`: a pattern that matches `customer_id`.
- `sql_column_privileges_column_pattern_underscore` — `ColumnName` `"ratin_"`: `_` matches one character, so `rating`.
- `sql_column_privileges_column_no_match` — an unknown column: a successful, empty result set.
- `sql_column_privileges_combined` — catalog `"flex_odbc_test"`, schema `"dbo"`, table `"customers"`, column `"name"`: the conjunction over the sample column.
- `sql_column_privileges_null_vs_empty` — null `ColumnName` (all columns for the table), then a valid zero-length `ColumnName` (a pattern matching only the empty name, successful empty); the cursor is closed between calls.
- `sql_column_privileges_table_name_null` — null `TableName` with valid other filters: `HY009`.
- `sql_column_privileges_negative_length` — `ColumnName` `"name"` with an explicit `NameLength4` of `-5`: `HY090`.
- `sql_column_privileges_open_cursor` — `SQLExecDirect` a SELECT (cursor open, no fetch), then call with valid filters: `24000`.
- `sql_column_privileges_after_prepare` — prepare a SELECT, call, `SQLCloseCursor`, `SQLExecute`: shows the prepared state was cleared (`HY010`).
- `sql_column_privileges_then_metadata` — call (cursor left untouched), then `SQLNumResultCols` and `SQLDescribeCol` on the 8 reference columns.
- `sql_column_privileges_then_fetch` — call (cursor left untouched), then `SQLFetch` and `SQLGetData` for column 1.
- `sql_column_privileges_after_disconnect` — `SQLDisconnect`, then call: D1 invalidates the statement (`SQL_INVALID_HANDLE`).
- `sql_column_privileges_stale_handle` — free the statement, then call: DM-screened (`SQL_INVALID_HANDLE`).
- `sql_column_privileges_null_handle` — `SQLColumnPrivileges(NULL, ...)`: DM-screened.

There is deliberately **no before-connect scenario**: a statement handle cannot
exist on an allocated-but-unconnected connection (`SQLAllocHandle(STMT)` is
`08003`).

## Expected outcomes

Captured from the SQL Server ODBC driver through the Windows Driver Manager.
`Match` is the fixture's matcher policy; `result` is never matched.

| Scenario | Call | Return | SQLSTATE | Match | Classification |
|---|---|---|---|---|---|
| `sql_column_privileges_all` | `SQLColumnPrivileges` (table `customers`) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_column_privileges_catalog` | `SQLColumnPrivileges` (`flex_odbc_test`) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_column_privileges_catalog_no_match` | `SQLColumnPrivileges` (bad catalog) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_column_privileges_catalog_percent_literal` | `SQLColumnPrivileges` (`fl%` catalog) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_column_privileges_schema` | `SQLColumnPrivileges` (`dbo` schema) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_column_privileges_schema_no_match` | `SQLColumnPrivileges` (bad schema) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_column_privileges_schema_percent_literal` | `SQLColumnPrivileges` (`d%` schema) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_column_privileges_table` | `SQLColumnPrivileges` (`customers`) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_column_privileges_table_percent_literal` | `SQLColumnPrivileges` (`custom%` table) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_column_privileges_table_no_match` | `SQLColumnPrivileges` (bad table) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_column_privileges_column` | `SQLColumnPrivileges` (column `name`) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_column_privileges_column_pattern_percent` | `SQLColumnPrivileges` (`cust%`) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_column_privileges_column_pattern_underscore` | `SQLColumnPrivileges` (`ratin_`) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_column_privileges_column_no_match` | `SQLColumnPrivileges` (bad column) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_column_privileges_combined` | `SQLColumnPrivileges` (`flex_odbc_test`/`dbo`/`customers`/`name`) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_column_privileges_null_vs_empty` | `SQLColumnPrivileges` (null column) | `SQL_SUCCESS` | — | return | flex / portable |
| | `SQLCloseCursor` | `SQL_SUCCESS` | — | return | |
| | `SQLColumnPrivileges` (`""` column) | `SQL_SUCCESS` | — | return | |
| `sql_column_privileges_table_name_null` | `SQLColumnPrivileges` (null `TableName`) | `SQL_ERROR` | `HY009` | return, sql_state | flex / portable |
| `sql_column_privileges_negative_length` | `SQLColumnPrivileges` (`NameLength4` -5) | `SQL_ERROR` | `HY090` | return, sql_state | flex / dm |
| `sql_column_privileges_open_cursor` | `SQLExecDirect` | `SQL_SUCCESS` | — | return | flex / portable |
| | `SQLColumnPrivileges` | `SQL_ERROR` | `24000` | return, sql_state | |
| `sql_column_privileges_after_prepare` | `SQLPrepare` | `SQL_SUCCESS` | — | return | flex / portable |
| | `SQLColumnPrivileges` | `SQL_SUCCESS` | — | return | |
| | `SQLCloseCursor` | `SQL_SUCCESS` | — | return | |
| | `SQLExecute` | `SQL_ERROR` | `HY010` | return, sql_state | |
| `sql_column_privileges_then_metadata` | `SQLColumnPrivileges` | `SQL_SUCCESS` | — | return | flex / portable |
| | `SQLNumResultCols` | `SQL_SUCCESS` | — | return | |
| | `SQLDescribeCol` 1–8 | `SQL_SUCCESS` | — | return | |
| `sql_column_privileges_then_fetch` | `SQLColumnPrivileges` | `SQL_SUCCESS` | — | return | flex / portable |
| | `SQLFetch` | `SQL_SUCCESS` | — | return | |
| | `SQLGetData` col 1 | `SQL_SUCCESS` | — | return | |
| `sql_column_privileges_after_disconnect` | `SQLDisconnect` | `SQL_SUCCESS` | — | return | flex / portable |
| | `SQLColumnPrivileges` | `SQL_INVALID_HANDLE` | — | return, sql_state | |
| `sql_column_privileges_stale_handle` | `SQLFreeHandle(STMT)` | `SQL_SUCCESS` | — | return | flex / dm |
| | `SQLColumnPrivileges` | `SQL_INVALID_HANDLE` | — | return | |
| `sql_column_privileges_null_handle` | `SQLColumnPrivileges(NULL, ...)` | `SQL_INVALID_HANDLE` | — | return | flex / dm |

Captured values recorded for reference only (never matched):

| Scenario | Captured result |
|---|---|
| `sql_column_privileges_all` | 8 columns; 28 rows for `customers`: seven columns × four privileges (`INSERT`, `REFERENCES`, `SELECT`, `UPDATE`), grantor/grantee `dbo`, `IS_GRANTABLE` `YES` |
| `sql_column_privileges_catalog` | 8 columns; rows limited to catalog `flex_odbc_test` |
| `sql_column_privileges_catalog_no_match` | 8 columns; 0 rows |
| `sql_column_privileges_catalog_percent_literal` | 8 columns; 0 rows (literal `fl%`) |
| `sql_column_privileges_schema` | 8 columns; the sample schema's rows |
| `sql_column_privileges_schema_no_match` | 8 columns; 0 rows |
| `sql_column_privileges_schema_percent_literal` | 8 columns; 0 rows (literal `d%`) |
| `sql_column_privileges_table` | 8 columns; the `customers` rows |
| `sql_column_privileges_table_percent_literal` | 8 columns; 0 rows (literal `custom%`) |
| `sql_column_privileges_table_no_match` | 8 columns; 0 rows |
| `sql_column_privileges_column` | 8 columns; the four `name` rows |
| `sql_column_privileges_column_pattern_percent` | 8 columns; `cust%` matches `customer_id` (4 rows) |
| `sql_column_privileges_column_pattern_underscore` | 8 columns; `ratin_` matches `rating` (4 rows) |
| `sql_column_privileges_column_no_match` | 8 columns; 0 rows |
| `sql_column_privileges_combined` | 8 columns; the four `name` rows |
| `sql_column_privileges_null_vs_empty` | null: 8 columns, 28 rows; `""`: 8 columns, 0 rows |
| `sql_column_privileges_table_name_null` | `[Microsoft][ODBC Driver Manager] Invalid use of null pointer` |
| `sql_column_privileges_negative_length` | `[Microsoft][ODBC Driver Manager] Invalid string or buffer length` |
| `sql_column_privileges_open_cursor` | `[Microsoft][ODBC SQL Server Driver]Invalid cursor state` |
| `sql_column_privileges_after_prepare` | `SQLExecute` `HY010` (message not matched) |
| `sql_column_privileges_then_metadata` | `SQLNumResultCols` 8; `SQLDescribeCol` 1–8 all `SQL_SUCCESS` |
| `sql_column_privileges_then_fetch` | first row column 1 is `flex_odbc_test` |
| `sql_column_privileges_after_disconnect` | `SQL_INVALID_HANDLE` |
| `sql_column_privileges_stale_handle` | `SQL_INVALID_HANDLE` |
| `sql_column_privileges_null_handle` | `SQL_INVALID_HANDLE` |

## Resolved decisions

- **`TableName` is required.** The reference says the TableName argument cannot
  be a null pointer, and its `HY009` row lists that clause without `(DM)`. The
  capture returns `SQL_ERROR`/`HY009`, so the host must enforce it. The other
  three names are unconstrained when null under the effective `SQL_FALSE`
  default (the baseline never sets the attribute), and `HY009` when
  `SQL_ATTR_METADATA_ID` is `SQL_TRUE` (reference-derived phase-5 scenario).
- **One pattern dimension.** `ColumnName` is the only string search pattern;
  `CatalogName`, `SchemaName`, and `TableName` are literal. The capture confirms
  `%` is literal in each of the three (`0` rows) and a wildcard in `ColumnName`
  (`cust%` → `customer_id`, `ratin_` → `rating`).
- **Null vs empty.** A null `ColumnName` leaves the column dimension
  unconstrained; `""` is a distinct pattern matching only the empty column name.
  `sql_column_privileges_null_vs_empty` pins the full list then the empty
  column's successful empty result.
- **Negative length.** A negative name length other than `SQL_NTS` with a
  non-null name is `HY090` (reference DM; capture message from the Driver
  Manager). The scenario is classified `dm`.
- **Open-cursor order.** The `24000` gate is checked with valid filters, so it
  is not masked by any argument check; the capture shows `SQL_ERROR`/`24000` and
  the open cursor is not replaced.
- **Prepared state.** A successful catalog call replaces the statement's query
  state; `SQLExecute` afterwards is `SQL_ERROR`/`HY010` (captured).
- **Invalid handles.** A null handle and a freed handle are
  `SQL_INVALID_HANDLE` (DM-screened); a disconnected connection is
  `SQL_INVALID_HANDLE` uniformly (D1).
- **8 result columns.** The backend supplies the 8 columns in the reply's
  `Result`; the host installs that shape and does not synthesize values.
- **Ordering.** The reference ordering is reference-only: no scenario matches
  row order or values. The backend contract still follows it.

## Replay plan

- **`DriverApi` surface.** Add a `column_privileges(statement, catalog, schema,
  table, column)` method named after the entrypoint (`SQLColumnPrivileges` →
  `column_privileges`), with each filter represented by the existing `FilterArg`
  decoding so a null pointer, a NUL-terminated buffer, and an explicit length
  can be passed.
- **Call decoding.** The handle is `"stmt"`/`"null"`; a null handle goes to the
  driver and returns `SQL_INVALID_HANDLE`. The four filters decode from
  `catalog`/`schema`/`table`/`column` (with the recorded `*Text`/`*Length`). No
  result summary is needed: the fixture matches only `return`/`sql_state`; the
  recorded `result` is reference-only. Later metadata/fetch steps read the
  cursor through the existing methods.
- **Registry.** `"SQLColumnPrivileges"` is added to `KNOWN_CALLS` in
  `test-harness/src/function_baseline_replay.rs` in this fixture commit and is
  deliberately **not** in `SUPPORTED_CALLS`. When the entrypoint lands, add it
  to `SUPPORTED_CALLS` with an `execute_step` arm.
- **`PENDING_REPLAY`.** No explicit entries are added. The 22 flex/portable
  scenarios are auto-pending on the missing replay mapping (the
  `classify_scenario` reason: `SQLColumnPrivileges` has no replay mapping yet);
  the three `dm` scenarios never replay. The harness tests stay green.
- **Golden list.** When the mapping lands and the 22 scenarios go green, add
  them to `replayable_scenarios_are_the_expected_set` in
  `test-harness/src/function_baseline_replay.rs` in the same commit; that test
  deliberately fails until the new replayable set is acknowledged.
- **Assertions.** `step_matches`; `match` is `["return"]` for every successful
  call and `["return", "sql_state"]` for the `HY009`, `HY090`, `24000`, and
  `HY010` errors. No `result` field is matched.
- **Value policy.** The fixture never pins a row value, row order, privilege
  name, grantor, grantee, or `IS_GRANTABLE`. The mock and CSV samples expose
  their sample rows and pin them in their own test layers.

Per-scenario replay outcome:

| Scenario | Now | After `SQLColumnPrivileges` lands |
|---|---|---|
| `sql_column_privileges_all` | pending (no mapping) | green (`SQL_SUCCESS`) |
| `sql_column_privileges_catalog` | pending | green |
| `sql_column_privileges_catalog_no_match` | pending | green (successful empty result) |
| `sql_column_privileges_catalog_percent_literal` | pending | green (successful empty result) |
| `sql_column_privileges_schema` | pending | green |
| `sql_column_privileges_schema_no_match` | pending | green (successful empty result) |
| `sql_column_privileges_schema_percent_literal` | pending | green (successful empty result) |
| `sql_column_privileges_table` | pending | green |
| `sql_column_privileges_table_percent_literal` | pending | green (successful empty result) |
| `sql_column_privileges_table_no_match` | pending | green (successful empty result) |
| `sql_column_privileges_column` | pending | green |
| `sql_column_privileges_column_pattern_percent` | pending | green |
| `sql_column_privileges_column_pattern_underscore` | pending | green |
| `sql_column_privileges_column_no_match` | pending | green (successful empty result) |
| `sql_column_privileges_combined` | pending | green |
| `sql_column_privileges_null_vs_empty` | pending | green (full list, then empty result) |
| `sql_column_privileges_table_name_null` | pending | green (`SQL_ERROR`/`HY009`) |
| `sql_column_privileges_open_cursor` | pending | green (`SQL_ERROR`/`24000`) |
| `sql_column_privileges_after_prepare` | pending | green (`SQLExecute` `HY010`) |
| `sql_column_privileges_then_metadata` | pending | green (metadata reads the catalog IRD) |
| `sql_column_privileges_then_fetch` | pending | green (fetch/get-data read the catalog page) |
| `sql_column_privileges_after_disconnect` | pending | green (`SQL_INVALID_HANDLE`) |
| `sql_column_privileges_negative_length` | never replays (dm) | never replays; host-only test pins `HY090` |
| `sql_column_privileges_stale_handle` | never replays (dm) | never replays; host-only test pins `SQL_INVALID_HANDLE` |
| `sql_column_privileges_null_handle` | never replays (dm) | never replays; host-only test pins `SQL_INVALID_HANDLE` |

## Shared-file updates (coder)

Recompute counts from the tree; do not copy them from this brief.

- **Proto.** `proto/statement.proto`: add `GetColumnPrivilegesRequest` with
  `connection_id`, `statement_id`, optional `catalog`, `schema`, `table`,
  `column`, and `max_rows`. `proto/driver.proto`:
  `GetColumnPrivilegesRequest get_column_privileges = 34;` in the request
  `oneof body` (30 is `cancel`, 31 is `get_procedures`, 32 is
  `get_procedure_columns`, 33 is `get_table_privileges`). The reply reuses
  `OperationResponse`.
- **Host.** Add the ANSI `SQLColumnPrivileges` export in `sdk/src/odbc/ffi/` and
  the owning-object method (ADR 0003), mirroring `SQLTablePrivileges`: validate
  the handle and connection, reject a null `TableName` with `HY009`, run the
  `24000` open-cursor gate, reject a negative length other than `SQL_NTS` with
  `HY090`, then `begin_catalog_call`/forward the four filters,
  `install_catalog_result` from the reply's `Result`/`Page`, and clear prepared
  state.
- **Mock and samples.** `test-harness/src/bin/mock_sidecar.rs`: handle the
  `get_column_privileges` request and add a filtered column-privilege catalog.
  Implement the same request in the Rust, C#, and Java CSV backends (their
  routers and `ISidecarBackend`/`Backend`/`StatementHandler` equivalents),
  returning the 8-column sample rows.
- **Functions table.** `sdk/src/odbc/functions.rs`:
  `SQL_API_SQLCOLUMNPRIVILEGES` (id 56) is defined as unsupported; set it to
  `true` and add `"SQL_API_SQLCOLUMNPRIVILEGES"` to the
  `exported_entrypoints_are_supported` test list.
- **Exports.** `sdk/abi-tests/exported-symbols.txt`: add
  `"SQLColumnPrivileges"` (no W form in this slice). The ABI test
  (`sdk/abi-tests/tests/export_table.rs`) and `scripts/test.ps1` compare the
  actual DLL export table against this shared list in both directions; there is
  no `EXPORTED` array or script export array to grow. Add its ABI test.
- **Supported-function counts.** Update
  `test-harness/tests/connection_get_functions.rs` (the exported-symbol and
  supported-id counts and the `set_bits` assertion) for the new id.
- **Rules and docs that carry the count / remaining list.**
  `.claude/rules/odbc-behavior.md`: add a `SQLColumnPrivileges` bullet mirroring
  `SQLTablePrivileges` (sidecar-backed; literal catalog/schema/table and pattern
  column; TableName required `HY009`; null `""` distinct under the default
  `METADATA_ID` `SQL_FALSE`; identifier semantics and null `HY009` under
  `SQL_TRUE` per `docs/test-specs/phase-5/sql-attributes.md`; the `HY090`; the
  `24000` gate; the 8 columns; prepared-state clearing). `docs/archive/roadmap.md`: the Phase 5 row adds ANSI
  `SQLColumnPrivileges` and leaves `SQLColumnPrivilegesW` as the remaining
  reference W-list entry. `docs/handoff.md`: adjust the "Not implemented" list
  and the replay-count sentence.
- **Wide form.** `SQLColumnPrivilegesW` is a **separate later PR**, not part of
  this ANSI slice. Do not add its export, scenarios, or `SQLGetFunctions` id
  here.

## Conflicts / pending

- **No reference/capture conflict.** The required TableName (`HY009`), the
  literal catalog/schema/table and pattern column, the negative-length `HY090`,
  the open-cursor `24000`, and the 8 result columns all agree between the
  reference and the capture. The `SQL_TRUE` identifier and null-`HY009` clauses
  also agree between the reference and the phase-5 scenarios; they are
  reference-derived with no capture because the baseline leaves the attribute
  at `SQL_FALSE`.
- **`HY090` is DM-produced but the tool records `origin` as `driver`.** The
  message is `[Microsoft][ODBC Driver Manager] ...` and the reference annotates
  it (DM); the origin heuristic labels any diagnostic attached to a valid
  statement handle as `driver`. The scenario is classified `portability =
  "dm"` (the `SQLTablePrivileges` precedent), so the label does not change
  replay policy.
- **Null `TableName` is DM-produced in the capture.** The message is
  `[Microsoft][ODBC Driver Manager] Invalid use of null pointer`, but the
  reference lists the TableName-null `HY009` without `(DM)`; it is the driver's
  argument rule. The scenario stays flex/portable so the host enforces it.
- **SQL Server returns wide character columns.** The six name columns are
  `SQL_WVARCHAR` where the reference says `Varchar`. This is the same character
  family and the reference permits driver-defined metadata; it is not a
  capture/reference conflict.
- **Captured rows are not portable.** SQL Server returns its own catalog,
  schema, owner/grants, privilege names, and system-object rows. The helper
  keeps only the sample tables' rows; none of it is matched.
- **Ordering cannot be observed as a contract.** The reference ordering is
  reference-only; no scenario matches row order.
- **Pending replay dependency.** The 22 flex/portable scenarios stay
  auto-pending until the host entrypoint, replay mapping, mock, and sample
  backends land. No explicit `PENDING_REPLAY` entry and no `docs/archive/deferred.md`
  entry are added for them (the `SQLTablePrivileges` fixture precedent).
