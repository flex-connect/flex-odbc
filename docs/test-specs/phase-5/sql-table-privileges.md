# SQLTablePrivileges (Phase 5)

## Reference

- [SQLTablePrivileges function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqltableprivileges-function?view=sql-server-ver17)
  — syntax, the seven arguments (three names and three lengths), the
  CatalogName literal / SchemaName and TableName pattern distinction, the
  `SQL_ATTR_METADATA_ID` `HY009` clauses, the 7-column result set, and the
  ordering rule.
- [Arguments in Catalog Functions](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/arguments-in-catalog-functions?view=sql-server-ver17)
  — `SQL_ATTR_METADATA_ID` `SQL_FALSE` (the default) makes these ordinary
  argument values; `SQL_TRUE` makes all three identifier arguments.
- `um/sql.h` and `um/sqlext.h` (Windows SDK 10.0.26100.0) — `SQL_NTS` (-3) and
  the ANSI entrypoint signature.

ANSI `SQLTablePrivileges` only. `SQLTablePrivilegesW` is a **separate later
Phase 5 PR** (it is on the remaining W-list) and is out of scope for this
slice; this fixture adds no wide export or wide scenario. It is the prerequisite
for that wide form under D18.

## Reference digest

Verbatim from the page above. Do not paraphrase.

### Syntax

```cpp
SQLRETURN SQLTablePrivileges(
     SQLHSTMT      StatementHandle,
     SQLCHAR *     CatalogName,
     SQLSMALLINT   NameLength1,
     SQLCHAR *     SchemaName,
     SQLSMALLINT   NameLength2,
     SQLCHAR *     TableName,
     SQLSMALLINT   NameLength3);
```

### Arguments

*StatementHandle* [Input] Statement handle.

*CatalogName* [Input] Table catalog. If a driver supports catalogs for some
tables but not for others, such as when the driver retrieves data from
different DBMSs, an empty string ("") denotes those tables that do not have
catalogs. *CatalogName* cannot contain a string search pattern.

If the SQL_ATTR_METADATA_ID statement attribute is set to SQL_TRUE,
*CatalogName* is treated as an identifier and its case is not significant. If
it is SQL_FALSE, *CatalogName* is an ordinary argument; it is treated
literally, and its case is significant. For more information, see [Arguments in
Catalog Functions](../develop-app/arguments-in-catalog-functions).

*NameLength1* [Input] Length in characters of \**CatalogName*.

*SchemaName* [Input] String search pattern for schema names. If a driver
supports schemas for some tables but not for others, such as when the driver
retrieves data from different DBMSs, an empty string ("") denotes those tables
that do not have schemas.

If the SQL_ATTR_METADATA_ID statement attribute is set to SQL_TRUE,
*SchemaName* is treated as an identifier and its case is not significant. If it
is SQL_FALSE, *SchemaName* is a pattern value argument; it is treated
literally, and its case is significant.

*NameLength2* [Input] Length in characters of \**SchemaName*.

*TableName* [Input] String search pattern for table names.

If the SQL_ATTR_METADATA_ID statement attribute is set to SQL_TRUE,
*TableName* is treated as an identifier and its case is not significant. If it
is SQL_FALSE, *TableName* is a pattern value argument; it is treated
literally, and its case is significant.

*NameLength3* [Input] Length in characters of \**TableName*.

### Returns

SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_STILL_EXECUTING, SQL_ERROR, or
SQL_INVALID_HANDLE.

### SQLSTATE (Diagnostics)

When **SQLTablePrivileges** returns SQL_ERROR or SQL_SUCCESS_WITH_INFO, an
associated SQLSTATE value may be obtained by calling **SQLGetDiagRec** with a
*HandleType* of SQL_HANDLE_STMT and a *Handle* of *StatementHandle*. The
following table lists the SQLSTATE values commonly returned by
**SQLTablePrivileges** and explains each one in the context of this function;
the notation "(DM)" precedes the descriptions of SQLSTATEs returned by the
Driver Manager. The return code associated with each SQLSTATE value is
SQL_ERROR, unless noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| 24000 | Invalid cursor state | A cursor was open on the *StatementHandle*, and **SQLFetch** or **SQLFetchScroll** had been called. This error is returned by the Driver Manager if **SQLFetch** or **SQLFetchScroll** has not returned SQL_NO_DATA and is returned by the driver if **SQLFetch** or **SQLFetchScroll** has returned SQL_NO_DATA. A cursor was open on the *StatementHandle*, but **SQLFetch** or **SQLFetchScroll** had not been called. |
| 40001 | Serialization failure | The transaction was rolled back due to a resource deadlock with another transaction. |
| 40003 | Statement completion unknown | The associated connection failed during the execution of this function, and the state of the transaction cannot be determined. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
| HY008 | Operation canceled | Asynchronous processing was enabled for the *StatementHandle*. The **SQLTablePrivileges** function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle*. Then the **SQLTablePrivileges** function was called again on the *StatementHandle*. The **SQLTablePrivileges** function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle* from a different thread in a multithread application. |
| HY009 | Invalid use of null pointer | The SQL_ATTR_METADATA_ID statement attribute was set to SQL_TRUE, the *CatalogName* argument was a null pointer, and the SQL_CATALOG_NAME *InfoType* returns that catalog names are supported. (DM) The SQL_ATTR_METADATA_ID statement attribute was set to SQL_TRUE, and the *SchemaName* or *TableName* argument was a null pointer. |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. This asynchronous function was still executing when the **SQLTablePrivileges** function was called. (DM) **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** was called for the *StatementHandle* and returned SQL_PARAM_DATA_AVAILABLE. This function was called before data was retrieved for all streamed parameters. (DM) An asynchronously executing function (not this one) was called for the *StatementHandle* and was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for the *StatementHandle* and returned SQL_NEED_DATA. This function was called before data was sent for all data-at-execution parameters or columns. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY090 | Invalid string or buffer length | (DM) The value of one of the name length arguments was less than 0 but not equal to SQL_NTS. The value of one of the name length arguments exceeded the maximum length value for the corresponding qualifier or name. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about the suspended state, see [SQLEndTran Function](sqlendtran-function). |
| HYC00 | Optional feature not implemented | A catalog was specified, and the driver or data source does not support catalogs. A schema was specified, and the driver or data source does not support schemas. A string search pattern was specified for the table schema, table name, or column name, and the data source does not support search patterns for one or more of those arguments. The combination of the current settings of the SQL_ATTR_CONCURRENCY and SQL_ATTR_CURSOR_TYPE statement attributes was not supported by the driver or data source. The SQL_ATTR_USE_BOOKMARKS statement attribute was set to SQL_UB_VARIABLE, and the SQL_ATTR_CURSOR_TYPE statement attribute was set to a cursor type for which the driver does not support bookmarks. |
| HYT00 | Timeout expired | The query timeout period expired before the data source returned the result set. The timeout period is set through **SQLSetStmtAttr**, SQL_ATTR_QUERY_TIMEOUT. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL_ATTR_CONNECTION_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver associated with the *StatementHandle* does not support the function. |
| IM017 | Polling is disabled in asynchronous notification mode | Whenever the notification model is used, polling is disabled. |
| IM018 | **SQLCompleteAsync** has not been called to complete the previous asynchronous operation on this handle. | If the previous function call on the handle returns SQL_STILL_EXECUTING and if notification mode is enabled, **SQLCompleteAsync** must be called on the handle to do post-processing and complete the operation. |

### Comments (ordering, result set)

The *SchemaName* and *TableName* arguments accept search patterns. For more
information about valid search patterns, see [Pattern Value
Arguments](../develop-app/pattern-value-arguments).

**SQLTablePrivileges** returns the results as a standard result set, ordered by
TABLE_CAT, TABLE_SCHEM, TABLE_NAME, PRIVILEGE, and GRANTEE.

To determine the actual lengths of the TABLE_CAT, TABLE_SCHEM, and TABLE_NAME
columns, an application can call **SQLGetInfo** with the
SQL_MAX_CATALOG_NAME_LEN, SQL_MAX_SCHEMA_NAME_LEN, and SQL_MAX_TABLE_NAME_LEN
options.

The following columns have been renamed for ODBC *3.x*. The column name changes
do not affect backward compatibility because applications bind by column
number.

| ODBC 2.0 column | ODBC*3.x*column |
| --- | --- |
| TABLE_QUALIFIER | TABLE_CAT |
| TABLE_OWNER | TABLE_SCHEM |

The following table lists the columns in the result set. Additional columns
beyond column 7 (IS_GRANTABLE) can be defined by the driver. An application
should gain access to driver-specific columns by counting down from the end of
the result set rather than specifying an explicit ordinal position.

| Column name | Column number | Data type | Comments |
| --- | --- | --- | --- |
| TABLE_CAT (ODBC 1.0) | 1 | Varchar | Catalog name; NULL if not applicable to the data source. If a driver supports catalogs for some tables but not for others, such as when the driver retrieves data from different DBMSs, it returns an empty string ("") for those tables that do not have catalogs. |
| TABLE_SCHEM (ODBC 1.0) | 2 | Varchar | Schema name; NULL if not applicable to the data source. If a driver supports schemas for some tables but not for others, such as when the driver retrieves data from different DBMSs, it returns an empty string ("") for those tables that do not have schemas. |
| TABLE_NAME (ODBC 1.0) | 3 | Varchar not NULL | Table name. |
| GRANTOR (ODBC 1.0) | 4 | Varchar | Name of the user who granted the privilege; NULL if not applicable to the data source. For all rows in which the value in the GRANTEE column is the owner of the object, the GRANTOR column will be "\_SYSTEM". |
| GRANTEE (ODBC 1.0) | 5 | Varchar not NULL | Name of the user to whom the privilege was granted. |
| PRIVILEGE (ODBC 1.0) | 6 | Varchar not NULL | The table privilege. May be one of the following or a data source-specific privilege. SELECT: The grantee is permitted to retrieve data for one or more columns of the table. INSERT: The grantee is permitted to insert new rows containing data for one or more columns into the table. UPDATE: The grantee is permitted to update the data in one or more columns of the table. DELETE: The grantee is permitted to delete rows of data from the table. REFERENCES: The grantee is permitted to refer to one or more columns of the table within a constraint (for example, a unique, referential, or table check constraint). The scope of action permitted the grantee by a given table privilege is data source-dependent. For example, the UPDATE privilege might permit the grantee to update all columns in a table on one data source and only those columns for which the grantor has the UPDATE privilege on another data source. |
| IS_GRANTABLE (ODBC 1.0) | 7 | Varchar | Indicates whether the grantee is permitted to grant the privilege to other users; "YES", "NO", or NULL if unknown or not applicable to the data source. A privilege is either grantable or not grantable but not both. The result set returned by **SQLColumnPrivileges** will never contain two rows for which all columns except the IS_GRANTABLE column contain the same value. |

## Scope of this slice

`SQLTablePrivileges` is **sidecar-backed**, like `SQLTables`/`SQLColumns`/
`SQLPrimaryKeys`/`SQLForeignKeys`/`SQLStatistics`/`SQLProcedures`/
`SQLProcedureColumns`: the backend owns the catalog, the host forwards the
three names verbatim, and the backend returns the rows. The SQL Server capture
is the oracle only for the call's **shape**: return codes, `SQLSTATE`s, filter
behavior, sequence rules, and the result-set columns. The captured row values
(SQL Server's catalog `flex_odbc_test`, schema `dbo`, grantee `dbo`, the
privilege names, `IS_GRANTABLE`, and the 3,612 total rows over system objects)
are **backend-specific and reference-only**; no scenario matches `result`, a
row value, row order, or a grant.

### Filter semantics

`SQL_ATTR_METADATA_ID` is supported at statement and connection scope (phase
5; `docs/test-specs/phase-5/sql-attributes.md`) and its default is `SQL_FALSE`;
the baseline never sets it, so the captured scenarios use the default. Under
the effective `SQL_FALSE` (statement setting, else connection setting, else
`SQL_FALSE`) all three names are ordinary arguments:

- `CatalogName` is a **literal value**, not a search pattern: `%` and `_` match
  themselves, and the call is unconstrained when the pointer is null.
- `SchemaName` and `TableName` are **string search patterns**: `%` matches zero
  or more characters and `_` matches one character.
- A null pointer leaves that dimension unconstrained; a valid zero-length
  string is a distinct value (an empty catalog/schema, or a pattern that
  matches only the empty table name).
- The filters are read left to right; a negative length other than `SQL_NTS`
  is `HY090`.

Under effective `SQL_TRUE`, all three names are **identifier arguments**: a null
pointer is `HY009` (`CatalogName` included because `SQL_CATALOG_NAME` returns
`"Y"`), nondelimited text has trailing spaces removed and is folded uppercase
with case-insensitive matching, a `"`-delimited string is literal between the
delimiters, and `%`/`_` are literal. Those cases are reference-derived
scenarios in `docs/test-specs/phase-5/sql-attributes.md`
(`table_privileges_metadata_id_true_*`) — no capture.

### Result-set columns (reference)

Exactly the reference's 7 columns, in this order: `TABLE_CAT`,
`TABLE_SCHEM`, `TABLE_NAME`, `GRANTOR`, `GRANTEE`, `PRIVILEGE`,
`IS_GRANTABLE`, ordered by `TABLE_CAT`, `TABLE_SCHEM`, `TABLE_NAME`,
`PRIVILEGE`, `GRANTEE`. The SQL Server capture returns the five name columns as
`SQL_WVARCHAR` and `PRIVILEGE`/`IS_GRANTABLE` as `SQL_VARCHAR`; the host
installs the backend's `Result` unchanged (same character family as the
`SQLProcedureColumns` capture; see "Conflicts / pending"). A driver may define
additional columns beyond column 7.

### Host behavior to pin

- A negative name length other than `SQL_NTS` with a non-null name is
  `HY090` (reference DM).
- An open cursor is `SQL_ERROR`/`24000` checked before any state change; the
  open cursor is not replaced or closed.
- A successful call installs the reply's `Result`/`Page` and opens a cursor,
  clears prepared state (a following `SQLExecute` is `HY010`), and later
  metadata/fetch read the catalog IRD/page.
- A stale or disconnected handle is `SQL_INVALID_HANDLE` (D1); a null handle is
  DM-screened and never reaches the driver.
- The captured path leaves the effective `SQL_ATTR_METADATA_ID` at
  `SQL_FALSE`, so it has no `HY009` argument case; the null-identifier `HY009`
  path is the sidecar's under effective `SQL_TRUE` (phase-5 scenarios).

### Implementation approach (the coder's contract)

- **Wire request.** Add `GetTablePrivilegesRequest` with `connection_id`,
  `statement_id`, proto3-optional `catalog`/`schema`/`table`, plus
  `max_rows = PAGE_SIZE` (500). Field presence is the null-pointer distinction
  for each name; a zero-length string stays present and distinct. The envelope
  request entry is `get_table_privileges = 33` (29 is `get_statistics`, 30 is
  `cancel`, 31 is `get_procedures`, 32 is `get_procedure_columns`).
- **Reply and follow-up pages.** The backend answers with the existing
  `OperationResponse` `Result`/`Page` shape (7 columns, rows ordered by
  `TABLE_CAT, TABLE_SCHEM, TABLE_NAME, PRIVILEGE, GRANTEE`). Later pages reuse
  the existing `fetch` request, keyed by `(connection_id, statement_id)`.
- **Host.** Validate the statement handle and connection state, run the
  `24000` open-cursor gate, reject a negative name length (other than
  `SQL_NTS`) with `HY090`, forward the three filters verbatim (no host-side
  matching), install the returned `Result`/`Page` on the statement and open a
  cursor, and **clear any prepared state**. A stale/disconnected statement is
  `SQL_INVALID_HANDLE`.
- **Errors.** A transport failure is `08S01` with the sidecar shut down; an
  unexpected or malformed reply is `HY000`; a backend rejection is mapped from
  the operation reply.
- **Sample rows.** SQL Server returns five privileges (`DELETE`, `INSERT`,
  `REFERENCES`, `SELECT`, `UPDATE`) for each of `customers` and `orders`, granted
  by and to `dbo` with `IS_GRANTABLE` `YES`. Those values are backend-specific
  and reference-only; the mock sidecar and the CSV samples pin their own rows in
  their own test layers, and this fixture never matches them.

### Capture helper

`tools/sqlserver-baseline/Scenarios/TablePrivilegesScenarios.cs`
(`Scenarios.TablePrivileges`) is appended to `Catalog.All` after
`Scenarios.ProcedureColumns`, keeping the checked-in JSON insertion-only.
`ScenarioContext.GetTablePrivileges` records each filter's kind in the step args:

- `catalog`/`schema`/`table`: `"null"`, `"nts"`, or `"explicit"`.
- `<name>Text`: the ANSI text for the non-null kinds (an empty string is
  recorded as `""`, distinct from a null pointer).
- `<name>Length`: the character count for the `"explicit"` kind only.

On success the helper reads the result set with
`SQLNumResultCols`/`SQLDescribeCol`/`SQLFetch`/`SQLGetData` in the `Run`
customize hook, outside the recorded steps. It stores `columnCount`, the
returned column definitions, the total `rowCount`, and rows whose `TABLE_NAME`
is one of the sample catalog's tables, with the 7 reference fields. Those values
are reference-only and never matched. Scenarios that exercise the cursor pass
`readResult: false`.

## Scenarios

All scenarios live in `tools/sqlserver-baseline/Scenarios/TablePrivilegesScenarios.cs`
(`Scenarios.TablePrivileges`).

- `sql_table_privileges_all` — all three filters null: the unfiltered list with
  the reference's 7 columns (not `HY009`; `METADATA_ID` is `SQL_FALSE`).
- `sql_table_privileges_catalog` — `CatalogName` `"flex_odbc_test"`, schema and
  table null: the loaded database's privileges.
- `sql_table_privileges_catalog_no_match` — an unknown catalog: a successful,
  empty result set.
- `sql_table_privileges_catalog_percent_literal` — `CatalogName` `"fl%"`: the
  literal value cannot contain a search pattern, so `%` matches itself and the
  result is empty.
- `sql_table_privileges_schema` — `SchemaName` `"dbo"`, table null: the sample
  schema's privileges.
- `sql_table_privileges_schema_pattern_percent` — `SchemaName` `"d%"`: a
  pattern that matches `dbo`.
- `sql_table_privileges_schema_no_match` — an unknown schema: a successful,
  empty result set.
- `sql_table_privileges_table` — `TableName` `"customers"` (`SQL_NTS`).
- `sql_table_privileges_table_pattern_percent` — `TableName` `"custom%"`: a
  pattern that matches `customers`.
- `sql_table_privileges_table_pattern_underscore` — `TableName`
  `"customer_"`: `_` matches one character, so `customers` and not `orders`.
- `sql_table_privileges_table_no_match` — an unknown table: a successful,
  empty result set.
- `sql_table_privileges_combined` — catalog `"flex_odbc_test"`, schema
  `"dbo"`, table `"customers"`: the conjunction over the sample table.
- `sql_table_privileges_null_vs_empty` — all null (the unfiltered list), then a
  valid zero-length `TableName` (a pattern matching only the empty name,
  successful empty); the cursor is closed between calls.
- `sql_table_privileges_negative_length` — `TableName` `"customers"` with an
  explicit `NameLength3` of `-5`: `HY090`.
- `sql_table_privileges_open_cursor` — `SQLExecDirect` a SELECT (cursor open, no
  fetch), then call with valid filters: `24000`.
- `sql_table_privileges_after_prepare` — prepare a SELECT, call,
  `SQLCloseCursor`, `SQLExecute`: shows the prepared state was cleared
  (`HY010`).
- `sql_table_privileges_then_metadata` — call (cursor left untouched), then
  `SQLNumResultCols` and `SQLDescribeCol` on the 7 reference columns.
- `sql_table_privileges_then_fetch` — call (cursor left untouched), then
  `SQLFetch` and `SQLGetData` for column 1.
- `sql_table_privileges_after_disconnect` — `SQLDisconnect`, then call: D1
  invalidates the statement (`SQL_INVALID_HANDLE`).
- `sql_table_privileges_stale_handle` — free the statement, then call:
  DM-screened (`SQL_INVALID_HANDLE`).
- `sql_table_privileges_null_handle` — `SQLTablePrivileges(NULL, ...)`:
  DM-screened.

There is deliberately **no before-connect scenario**: a statement handle cannot
exist on an allocated-but-unconnected connection (`SQLAllocHandle(STMT)` is
`08003`).

## Expected outcomes

Captured from the SQL Server ODBC driver through the Windows Driver Manager.
`Match` is the fixture's matcher policy; `result` is never matched.

| Scenario | Call | Return | SQLSTATE | Match | Classification |
|---|---|---|---|---|---|
| `sql_table_privileges_all` | `SQLTablePrivileges` (all null) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_table_privileges_catalog` | `SQLTablePrivileges` (`flex_odbc_test`) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_table_privileges_catalog_no_match` | `SQLTablePrivileges` (bad catalog) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_table_privileges_catalog_percent_literal` | `SQLTablePrivileges` (`fl%` catalog) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_table_privileges_schema` | `SQLTablePrivileges` (`dbo` schema) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_table_privileges_schema_pattern_percent` | `SQLTablePrivileges` (`d%` schema) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_table_privileges_schema_no_match` | `SQLTablePrivileges` (bad schema) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_table_privileges_table` | `SQLTablePrivileges` (`customers`) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_table_privileges_table_pattern_percent` | `SQLTablePrivileges` (`custom%`) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_table_privileges_table_pattern_underscore` | `SQLTablePrivileges` (`customer_`) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_table_privileges_table_no_match` | `SQLTablePrivileges` (bad table) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_table_privileges_combined` | `SQLTablePrivileges` (`flex_odbc_test`/`dbo`/`customers`) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_table_privileges_null_vs_empty` | `SQLTablePrivileges` (all null) | `SQL_SUCCESS` | — | return | flex / portable |
| | `SQLCloseCursor` | `SQL_SUCCESS` | — | return | |
| | `SQLTablePrivileges` (`""` table) | `SQL_SUCCESS` | — | return | |
| `sql_table_privileges_negative_length` | `SQLTablePrivileges` (`NameLength3` -5) | `SQL_ERROR` | `HY090` | return, sql_state | flex / dm |
| `sql_table_privileges_open_cursor` | `SQLExecDirect` | `SQL_SUCCESS` | — | return | flex / portable |
| | `SQLTablePrivileges` | `SQL_ERROR` | `24000` | return, sql_state | |
| `sql_table_privileges_after_prepare` | `SQLPrepare` | `SQL_SUCCESS` | — | return | flex / portable |
| | `SQLTablePrivileges` | `SQL_SUCCESS` | — | return | |
| | `SQLCloseCursor` | `SQL_SUCCESS` | — | return | |
| | `SQLExecute` | `SQL_ERROR` | `HY010` | return, sql_state | |
| `sql_table_privileges_then_metadata` | `SQLTablePrivileges` | `SQL_SUCCESS` | — | return | flex / portable |
| | `SQLNumResultCols` | `SQL_SUCCESS` | — | return | |
| | `SQLDescribeCol` 1–7 | `SQL_SUCCESS` | — | return | |
| `sql_table_privileges_then_fetch` | `SQLTablePrivileges` | `SQL_SUCCESS` | — | return | flex / portable |
| | `SQLFetch` | `SQL_SUCCESS` | — | return | |
| | `SQLGetData` col 1 | `SQL_SUCCESS` | — | return | |
| `sql_table_privileges_after_disconnect` | `SQLDisconnect` | `SQL_SUCCESS` | — | return | flex / portable |
| | `SQLTablePrivileges` | `SQL_INVALID_HANDLE` | — | return, sql_state | |
| `sql_table_privileges_stale_handle` | `SQLFreeHandle(STMT)` | `SQL_SUCCESS` | — | return | flex / dm |
| | `SQLTablePrivileges` | `SQL_INVALID_HANDLE` | — | return | |
| `sql_table_privileges_null_handle` | `SQLTablePrivileges(NULL, ...)` | `SQL_INVALID_HANDLE` | — | return | flex / dm |

Captured values recorded for reference only (never matched):

| Scenario | Captured result |
|---|---|
| `sql_table_privileges_all` | 7 columns; 3,612 total rows (system objects included); 10 rows for `customers`/`orders`: five privileges each (`DELETE`, `INSERT`, `REFERENCES`, `SELECT`, `UPDATE`), grantor/grantee `dbo`, `IS_GRANTABLE` `YES` |
| `sql_table_privileges_catalog` | 7 columns; rows limited to catalog `flex_odbc_test` |
| `sql_table_privileges_catalog_no_match` | 7 columns; 0 rows |
| `sql_table_privileges_catalog_percent_literal` | 7 columns; 0 rows (literal `fl%`) |
| `sql_table_privileges_schema` | 7 columns; the sample schema's rows |
| `sql_table_privileges_schema_pattern_percent` | 7 columns; `d%` matches `dbo` |
| `sql_table_privileges_schema_no_match` | 7 columns; 0 rows |
| `sql_table_privileges_table` | 7 columns; the `customers` rows |
| `sql_table_privileges_table_pattern_percent` | 7 columns; `custom%` matches `customers` |
| `sql_table_privileges_table_pattern_underscore` | 7 columns; `customer_` matches `customers`, not `orders` |
| `sql_table_privileges_table_no_match` | 7 columns; 0 rows |
| `sql_table_privileges_combined` | 7 columns; the `customers` rows |
| `sql_table_privileges_null_vs_empty` | all null: 7 columns, 3,612 rows; `""`: 7 columns, 0 rows |
| `sql_table_privileges_negative_length` | `[Microsoft][ODBC Driver Manager] Invalid string or buffer length` |
| `sql_table_privileges_open_cursor` | `[Microsoft][ODBC SQL Server Driver]Invalid cursor state` |
| `sql_table_privileges_after_prepare` | `SQLExecute` `HY010` (message not matched) |
| `sql_table_privileges_then_metadata` | `SQLNumResultCols` 7; `SQLDescribeCol` 1–7 all `SQL_SUCCESS` |
| `sql_table_privileges_then_fetch` | first row column 1 is `flex_odbc_test` |
| `sql_table_privileges_after_disconnect` | `SQL_INVALID_HANDLE` |
| `sql_table_privileges_stale_handle` | `SQL_INVALID_HANDLE` |
| `sql_table_privileges_null_handle` | `SQL_INVALID_HANDLE` |

## Resolved decisions

- **No `HY009` argument case in the capture.** The captured scenarios leave
  `SQL_ATTR_METADATA_ID` at its `SQL_FALSE` default, so a null `CatalogName`,
  `SchemaName`, or `TableName` is unconstrained. The all-null scenario is the
  unfiltered list, and the capture confirms `SQL_SUCCESS`. The reference's
  `HY009` clauses are conditional on effective `SQL_TRUE` and are pinned by the
  reference-derived phase-5 scenarios (`table_privileges_metadata_id_true_*`).
- **Catalog literal vs schema/table patterns.** `%` in `CatalogName` is
  literal (empty result); `%`/`_` in `SchemaName`/`TableName` are wildcards.
  The capture confirms both.
- **Null vs empty.** A null pointer leaves the dimension unconstrained; `""` is
  a distinct value (empty catalog/schema or an empty-name pattern).
  `sql_table_privileges_null_vs_empty` pins the full list then the empty
  table's successful empty result.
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
- **7 result columns.** The backend supplies the 7 columns in the reply's
  `Result`; the host installs that shape and does not synthesize values.
- **Ordering.** The reference ordering is reference-only: no scenario matches
  row order or values. The backend contract still follows it.

## Replay plan

- **`DriverApi` surface.** Add a `table_privileges(statement, catalog, schema,
  table)` method named after the entrypoint (`SQLTablePrivileges` →
  `table_privileges`), with each filter represented by the existing `FilterArg`
  decoding so a null pointer, a NUL-terminated buffer, and an explicit length
  can be passed.
- **Call decoding.** The handle is `"stmt"`/`"null"`; a null handle goes to the
  driver and returns `SQL_INVALID_HANDLE`. The three filters decode from
  `catalog`/`schema`/`table` (with the recorded `*Text`/`*Length`). No result
  summary is needed: the fixture matches only `return`/`sql_state`; the
  recorded `result` is reference-only. Later metadata/fetch steps read the
  cursor through the existing methods.
- **Registry.** `"SQLTablePrivileges"` is added to `KNOWN_CALLS` in
  `test-harness/src/function_baseline_replay.rs` in this fixture commit and is
  deliberately **not** in `SUPPORTED_CALLS`. When the entrypoint lands, add it
  to `SUPPORTED_CALLS` with an `execute_step` arm.
- **`PENDING_REPLAY`.** No explicit entries are added. The 18 flex/portable
  scenarios are auto-pending on the missing replay mapping (the
  `classify_scenario` reason: `SQLTablePrivileges` has no replay mapping yet);
  the three `dm` scenarios never replay. The harness tests stay green.
- **Golden list.** When the mapping lands and the 18 scenarios go green, add
  them to `replayable_scenarios_are_the_expected_set` in
  `test-harness/src/function_baseline_replay.rs` in the same commit; that test
  deliberately fails until the new replayable set is acknowledged.
- **Assertions.** `step_matches`; `match` is `["return"]` for every successful
  call and `["return", "sql_state"]` for the `HY090`, `24000`, and `HY010`
  errors. No `result` field is matched.
- **Value policy.** The fixture never pins a row value, row order, privilege
  name, grantor, grantee, or `IS_GRANTABLE`. The mock and CSV samples expose
  their sample rows and pin them in their own test layers.

Per-scenario replay outcome:

| Scenario | Now | After `SQLTablePrivileges` lands |
|---|---|---|
| `sql_table_privileges_all` | pending (no mapping) | green (`SQL_SUCCESS`) |
| `sql_table_privileges_catalog` | pending | green |
| `sql_table_privileges_catalog_no_match` | pending | green (successful empty result) |
| `sql_table_privileges_catalog_percent_literal` | pending | green (successful empty result) |
| `sql_table_privileges_schema` | pending | green |
| `sql_table_privileges_schema_pattern_percent` | pending | green |
| `sql_table_privileges_schema_no_match` | pending | green (successful empty result) |
| `sql_table_privileges_table` | pending | green |
| `sql_table_privileges_table_pattern_percent` | pending | green |
| `sql_table_privileges_table_pattern_underscore` | pending | green |
| `sql_table_privileges_table_no_match` | pending | green (successful empty result) |
| `sql_table_privileges_combined` | pending | green |
| `sql_table_privileges_null_vs_empty` | pending | green (full list, then empty result) |
| `sql_table_privileges_open_cursor` | pending | green (`SQL_ERROR`/`24000`) |
| `sql_table_privileges_after_prepare` | pending | green (`SQLExecute` `HY010`) |
| `sql_table_privileges_then_metadata` | pending | green (metadata reads the catalog IRD) |
| `sql_table_privileges_then_fetch` | pending | green (fetch/get-data read the catalog page) |
| `sql_table_privileges_after_disconnect` | pending | green (`SQL_INVALID_HANDLE`) |
| `sql_table_privileges_negative_length` | never replays (dm) | never replays; host-only test pins `HY090` |
| `sql_table_privileges_stale_handle` | never replays (dm) | never replays; host-only test pins `SQL_INVALID_HANDLE` |
| `sql_table_privileges_null_handle` | never replays (dm) | never replays; host-only test pins `SQL_INVALID_HANDLE` |

## Shared-file updates (coder)

Recompute counts from the tree; do not copy them from this brief.

- **Proto.** `proto/statement.proto`: add `GetTablePrivilegesRequest` with
  `connection_id`, `statement_id`, optional `catalog`, `schema`, `table`, and
  `max_rows`. `proto/driver.proto`: `GetTablePrivilegesRequest
  get_table_privileges = 33;` in the request `oneof body` (29 is
  `get_statistics`, 30 is `cancel`, 31 is `get_procedures`, 32 is
  `get_procedure_columns`). The reply reuses `OperationResponse`.
- **Host.** Add the ANSI `SQLTablePrivileges` export in `sdk/src/odbc/ffi/` and
  the owning-object method (ADR 0003), mirroring `SQLProcedures`: validate the
  handle and connection, run the `24000` open-cursor gate, reject a negative
  length other than `SQL_NTS` with `HY090`, then `begin_catalog_call`/forward
  the three filters, `install_catalog_result` from the reply's `Result`/`Page`,
  and clear prepared state.
- **Mock and samples.** `test-harness/src/bin/mock_sidecar.rs`: handle the
  `get_table_privileges` request and add a filtered table-privilege catalog.
  Implement the same request in the Rust, C#, and Java CSV backends (their
  routers and `ISidecarBackend`/`Backend`/`StatementHandler` equivalents),
  returning the 7-column sample rows.
- **Functions table.** `sdk/src/odbc/functions.rs`: `SQL_API_SQLTABLEPRIVILEGES`
  (id 70) is defined as unsupported; set it to `true` and add
  `"SQL_API_SQLTABLEPRIVILEGES"` to the `exported_entrypoints_are_supported`
  test list.
- **Exports.** `sdk/abi-tests/exported-symbols.txt`: add `"SQLTablePrivileges"`
  (no W form in this slice). The ABI test
  (`sdk/abi-tests/tests/export_table.rs`) and `scripts/test.ps1` compare the
  actual DLL export table against this shared list in both directions; there is
  no `EXPORTED` array or script export array to grow. Add its ABI test.
- **Supported-function counts.** Update
  `test-harness/tests/connection_get_functions.rs` (the exported-symbol and
  supported-id counts and the `set_bits` assertion) for the new id.
- **Rules and docs that carry the count / remaining list.**
  `.claude/rules/odbc-behavior.md`: add a `SQLTablePrivileges` bullet mirroring
  `SQLProcedures` (sidecar-backed; literal catalog and pattern schema/table;
  null unconstrained and `""` distinct under the default `METADATA_ID`
  `SQL_FALSE`; identifier semantics and null `HY009` under `SQL_TRUE` per
  `docs/test-specs/phase-5/sql-attributes.md`; the `HY090`; the `24000` gate;
  the 7 columns; prepared-state clearing); update
  the `SQLGetFunctions` and `SQLTables` bullets. `docs/archive/roadmap.md`: the Phase 5
  row adds ANSI `SQLTablePrivileges` and leaves `SQLTablePrivilegesW` on the
  remaining W-list. `docs/handoff.md`: adjust the "Not implemented" list and
  the replay-count sentence.
- **Wide form.** `SQLTablePrivilegesW` is a **separate later PR** (remaining
  W-list), not part of this ANSI slice. Do not add its export, scenarios, or
  `SQLGetFunctions` id here.

## Conflicts / pending

- **No reference/capture conflict.** The default-`SQL_FALSE` null behavior, the
  literal catalog, the schema/table patterns, the negative-length `HY090`, and
  the open-cursor `24000` all agree between the reference and the capture. The
  `SQL_TRUE` identifier and null-`HY009` clauses are reference-derived (no
  capture; the baseline leaves the attribute at `SQL_FALSE`) and pinned by the
  phase-5 scenarios.
- **`HY090` is DM-produced but the tool records `origin` as `driver`.** The
  message is `[Microsoft][ODBC Driver Manager] ...` and the reference annotates
  it (DM); the origin heuristic labels any diagnostic attached to a valid
  statement handle as `driver`. The scenario is classified `portability =
  "dm"` (the `SQLProcedures` precedent), so the label does not change replay
  policy.
- **SQL Server returns wide character columns.** The five name columns are
  `SQL_WVARCHAR` where the reference says `Varchar`. This is the same character
  family and the reference permits driver-defined metadata; it is not a
  capture/reference conflict.
- **Captured rows are not portable.** SQL Server returns its own catalog,
  schema, owner/grants, privilege names, and system-object rows. The helper
  keeps only the sample tables' rows; none of it is matched.
- **Ordering cannot be observed as a contract.** The reference ordering is
  reference-only; no scenario matches row order.
- **Pending replay dependency.** The 18 flex/portable scenarios stay
  auto-pending until the host entrypoint, replay mapping, mock, and sample
  backends land. No explicit `PENDING_REPLAY` entry and no `docs/archive/deferred.md`
  entry are added for them (the `SQLProcedures` fixture precedent).
