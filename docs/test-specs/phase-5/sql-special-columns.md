# SQLSpecialColumns (Phase 5)

## Reference

- [SQLSpecialColumns function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlspecialcolumns-function?view=sql-server-ver17)
  — syntax, the ten arguments, the `IdentifierType`/`Scope`/`Nullable`
  options, the required `TableName` `HY009`, the literal-name rule, and the
  eight-column result set ordered by `SCOPE`.
- [Arguments in Catalog Functions](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/arguments-in-catalog-functions?view=sql-server-ver17)
  — `SQL_ATTR_METADATA_ID` `SQL_FALSE` (the default) makes these ordinary
  argument values; `SQL_TRUE` makes all three identifier arguments.
- `um/sql.h` and `um/sqlext.h` (Windows SDK 10.0.26100.0) — `SQL_NTS` (-3),
  `SQL_BEST_ROWID` (1), `SQL_ROWVER` (2), `SQL_SCOPE_CURROW` (0),
  `SQL_SCOPE_TRANSACTION` (1), `SQL_SCOPE_SESSION` (2), `SQL_NO_NULLS` (0),
  `SQL_NULLABLE` (1), `SQL_PC_UNKNOWN` (0), `SQL_PC_NOT_PSEUDO` (1),
  `SQL_PC_PSEUDO` (2), and the ANSI entrypoint signature.

ANSI `SQLSpecialColumns` only. `SQLSpecialColumnsW` is a **separate later
Phase 5 PR** under D18 and is out of scope for this slice; this fixture adds no
wide export and no wide scenario.

## Reference digest

Verbatim from the page above. Do not paraphrase.

### Syntax

```cpp
SQLRETURN SQLSpecialColumns(
     SQLHSTMT      StatementHandle,
     SQLSMALLINT   IdentifierType,
     SQLCHAR *     CatalogName,
     SQLSMALLINT   NameLength1,
     SQLCHAR *     SchemaName,
     SQLSMALLINT   NameLength2,
     SQLCHAR *     TableName,
     SQLSMALLINT   NameLength3,
     SQLSMALLINT   Scope,
     SQLSMALLINT   Nullable);
```

### Arguments

*StatementHandle* [Input] Statement handle.

*IdentifierType* [Input] Type of column to return. Must be one of the following values:

SQL\_BEST\_ROWID: Returns the optimal column or set of columns that, by retrieving values from the column or columns, allows any row in the specified table to be uniquely identified. A column can be either a pseudo-column specifically designed for this purpose (as in Oracle ROWID or Ingres TID) or the column or columns of any unique index for the table.

SQL\_ROWVER: Returns the column or columns in the specified table, if any, that are automatically updated by the data source when any value in the row is updated by any transaction (as in SQLBase ROWID or Sybase TIMESTAMP).

*CatalogName* [Input] Catalog name for the table. If a driver supports catalogs for some tables but not for others, such as when the driver retrieves data from different DBMSs, an empty string ("") denotes those tables that do not have catalogs. *CatalogName* cannot contain a string search pattern.

If the SQL\_ATTR\_METADATA\_ID statement attribute is set to SQL\_TRUE, *CatalogName* is treated as an identifier and its case is not significant. If it is SQL\_FALSE, *CatalogName* is an ordinary argument; it is treated literally, and its case is significant. For more information, see [Arguments in Catalog Functions](../develop-app/arguments-in-catalog-functions).

*NameLength1* [Input] Length in characters of \**CatalogName*.

*SchemaName* [Input] Schema name for the table. If a driver supports schemas for some tables but not for others, such as when the driver retrieves data from different DBMSs, an empty string ("") denotes those tables that do not have schemas. *SchemaName* cannot contain a string search pattern.

If the SQL\_ATTR\_METADATA\_ID statement attribute is set to SQL\_TRUE, *SchemaName* is treated as an identifier and its case is not significant. If it is SQL\_FALSE, *SchemaName* is an ordinary argument; it is treated literally, and its case is significant.

*NameLength2* [Input] Length in characters of \**SchemaName*.

*TableName* [Input] Table name. This argument cannot be a null pointer. *TableName* cannot contain a string search pattern.

If the SQL\_ATTR\_METADATA\_ID statement attribute is set to SQL\_TRUE, *TableName* is treated as an identifier and its case is not significant. If it is SQL\_FALSE, *TableName* is an ordinary argument; it is treated literally, and its case is significant.

*NameLength3* [Input] Length in characters of \**TableName*.

*Scope* [Input] Minimum required scope of the rowid. The returned rowid may be of greater scope. Must be one of the following:

SQL\_SCOPE\_CURROW: The rowid is guaranteed to be valid only while positioned on that row. A later reselect using rowid may not return a row if the row was updated or deleted by another transaction.

SQL\_SCOPE\_TRANSACTION: The rowid is guaranteed to be valid for the duration of the current transaction.

SQL\_SCOPE\_SESSION: The rowid is guaranteed to be valid for the duration of the session (across transaction boundaries).

*Nullable* [Input] Determines whether to return special columns that can have a NULL value. Must be one of the following:

SQL\_NO\_NULLS: Exclude special columns that can have NULL values. Some drivers cannot support SQL\_NO\_NULLS, and these drivers will return an empty result set if SQL\_NO\_NULLS was specified. Applications should be prepared for this case and request SQL\_NO\_NULLS only if it is absolutely required.

SQL\_NULLABLE: Return special columns even if they can have NULL values.

### Returns

SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_STILL\_EXECUTING, SQL\_ERROR, or SQL\_INVALID\_HANDLE.

### SQLSTATE (Diagnostics)

When **SQLSpecialColumns** returns SQL\_ERROR or SQL\_SUCCESS\_WITH\_INFO, an associated SQLSTATE value may be obtained by calling **SQLGetDiagRec** with a *HandleType* of SQL\_HANDLE\_STMT and a *Handle* of *StatementHandle*. The following table lists the SQLSTATE values commonly returned by **SQLSpecialColumns** and explains each one in the context of this function; the notation "(DM)" precedes the descriptions of SQLSTATEs returned by the Driver Manager. The return code associated with each SQLSTATE value is SQL\_ERROR, unless noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| 24000 | Invalid cursor state | A cursor was open on the *StatementHandle*, and **SQLFetch** or **SQLFetchScroll** had been called. This error is returned by the Driver Manager if **SQLFetch** or **SQLFetchScroll** has not returned SQL\_NO\_DATA and is returned by the driver if **SQLFetch** or **SQLFetchScroll** has returned SQL\_NO\_DATA. A cursor was open on the *StatementHandle*, but **SQLFetch** or **SQLFetchScroll** had not been called. |
| 40001 | Serialization failure | The transaction was rolled back due to a resource deadlock with another transaction. |
| 40003 | Statement completion unknown | The associated connection failed during the execution of this function, and the state of the transaction cannot be determined. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
| HY008 | Operation canceled | Asynchronous processing was enabled for the *StatementHandle*. The function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle*. Then the function was called again on the *StatementHandle*. The function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle* from a different thread in a multithread application. |
| HY009 | Invalid use of null pointer | The *TableName* argument was a null pointer. The SQL\_ATTR\_METADATA\_ID statement attribute was set to SQL\_TRUE, the *CatalogName* argument was a null pointer, and the SQL\_CATALOG\_NAME *InfoType* returns that catalog names are supported. (DM) The SQL\_ATTR\_METADATA\_ID statement attribute was set to SQL\_TRUE, and the *SchemaName* argument was a null pointer. |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. This function was still executing when **SQLSpecialColumns** was called. (DM) **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** was called for the *StatementHandle* and returned SQL\_PARAM\_DATA\_AVAILABLE. This function was called before data was retrieved for all streamed parameters. (DM) An asynchronously executing function (not this one) was called for the *StatementHandle* and was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for the *StatementHandle* and returned SQL\_NEED\_DATA. This function was called before data was sent for all data-at-execution parameters or columns. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY090 | Invalid string or buffer length | (DM) The value of one of the length arguments was less than 0 but not equal to SQL\_NTS. The value of one of the length arguments exceeded the maximum length value for the corresponding name. The maximum length of each name can be obtained by calling **SQLGetInfo** with the *InfoType* values: SQL\_MAX\_CATALOG\_NAME\_LEN, SQL\_MAX\_SCHEMA\_NAME\_LEN, or SQL\_MAX\_TABLE\_NAME\_LEN. |
| HY097 | Column type out of range | (DM) An invalid *IdentifierType* value was specified. |
| HY098 | Scope type out of range | (DM) An invalid *Scope* value was specified. |
| HY099 | Nullable type out of range | (DM) An invalid *Nullable* value was specified. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see [SQLEndTran Function](sqlendtran-function). |
| HYC00 | Optional feature not implemented | A catalog was specified, and the driver or data source does not support catalogs. A schema was specified, and the driver or data source does not support schemas. The combination of the current settings of the SQL\_ATTR\_CONCURRENCY and SQL\_ATTR\_CURSOR\_TYPE statement attributes was not supported by the driver or data source. The SQL\_ATTR\_USE\_BOOKMARKS statement attribute was set to SQL\_UB\_VARIABLE, and the SQL\_ATTR\_CURSOR\_TYPE statement attribute was set to a cursor type for which the driver does not support bookmarks. |
| HYT00 | Timeout expired | The query timeout period expired before the data source returned the requested result set. The timeout period is set through **SQLSetStmtAttr**, SQL\_ATTR\_QUERY\_TIMEOUT. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL\_ATTR\_CONNECTION\_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver associated with the *StatementHandle* does not support the function. |
| IM017 | Polling is disabled in asynchronous notification mode | Whenever the notification model is used, polling is disabled. |
| IM018 | **SQLCompleteAsync** has not been called to complete the previous asynchronous operation on this handle. | If the previous function call on the handle returns SQL\_STILL\_EXECUTING and if notification mode is enabled, **SQLCompleteAsync** must be called on the handle to do post-processing and complete the operation. |

### Comments (arguments and result set)

When the *IdentifierType* argument is SQL\_BEST\_ROWID, **SQLSpecialColumns** returns the column or columns that uniquely identify each row in the table. These columns can always be used in a *select-list* or **WHERE** clause. **SQLColumns**, which is used to return a variety of information on the columns of a table, does not necessarily return the columns that uniquely identify each row, or columns that are automatically updated when any value in the row is updated by a transaction. For example, **SQLColumns** might not return the Oracle pseudo-column ROWID. This is why **SQLSpecialColumns** is used to return these columns. For more information, see [Uses of Catalog Data](../develop-app/uses-of-catalog-data).

Note

For more information on the general use, arguments, and returned data of ODBC catalog functions, see [Catalog Functions](../develop-app/catalog-functions).

If there are no columns that uniquely identify each row in the table, **SQLSpecialColumns** returns a rowset with no rows; a subsequent call to **SQLFetch** or **SQLFetchScroll** on the statement returns SQL\_NO\_DATA.

If the *IdentifierType*, *Scope*, or *Nullable* arguments specify characteristics that are not supported by the data source, **SQLSpecialColumns** returns an empty result set.

If the SQL\_ATTR\_METADATA\_ID statement attribute is set to SQL\_TRUE, the *CatalogName*, *SchemaName*, and *TableName* arguments are treated as identifiers, so they cannot be set to a null pointer in certain situations. (For more information, see [Arguments in Catalog Functions](../develop-app/arguments-in-catalog-functions).)

**SQLSpecialColumns** returns the results as a standard result set, ordered by SCOPE.

The following columns have been renamed for ODBC *3.x*. The column name changes do not affect backward compatibility because applications bind by column number.

| ODBC 2.0 column | ODBC*3.x*column |
| --- | --- |
| PRECISION | COLUMN\_SIZE |
| LENGTH | BUFFER\_LENGTH |
| SCALE | DECIMAL\_DIGITS |

To determine the actual length of the COLUMN\_NAME column, an application can call **SQLGetInfo** with the SQL\_MAX\_COLUMN\_NAME\_LEN option.

The following table lists the columns in the result set. Additional columns beyond column 8 (PSEUDO\_COLUMN) can be defined by the driver. An application should gain access to driver-specific columns by counting down from the end of the result set rather than specifying an explicit ordinal position. For more information, see [Data Returned by Catalog Functions](../develop-app/data-returned-by-catalog-functions).

| Column name | Column number | Data type | Comments |
| --- | --- | --- | --- |
| SCOPE (ODBC 1.0) | 1 | Smallint | Actual scope of the rowid. Contains one of the following values: SQL\_SCOPE\_CURROW SQL\_SCOPE\_TRANSACTION SQL\_SCOPE\_SESSION NULL is returned when *IdentifierType* is SQL\_ROWVER. For a description of each value, see the description of *Scope* in "Syntax," earlier in this section. |
| COLUMN\_NAME (ODBC 1.0) | 2 | Varchar not NULL | Column name. The driver returns an empty string for a column that does not have a name. |
| DATA\_TYPE (ODBC 1.0) | 3 | Smallint not NULL | SQL data type. This can be an ODBC SQL data type or a driver-specific SQL data type. For a list of valid ODBC SQL data types, see [SQL Data Types](../appendixes/sql-data-types). For information about driver-specific data types, see the driver's documentation. |
| TYPE\_NAME (ODBC 1.0) | 4 | Varchar not NULL | Data source-dependent data type name; for example, "CHAR", "VARCHAR", "MONEY", "LONG VARBINARY", or "CHAR ( ) FOR BIT DATA". |
| COLUMN\_SIZE (ODBC 1.0) | 5 | Integer | The size of the column on the data source. For more information concerning column size, see [Column Size, Decimal Digits, Transfer Octet Length, and Display Size](../appendixes/column-size-decimal-digits-transfer-octet-length-and-display-size). |
| BUFFER\_LENGTH (ODBC 1.0) | 6 | Integer | The length in bytes of data transferred on an **SQLGetData** or **SQLFetch** operation if SQL\_C\_DEFAULT is specified. For numeric data, this size may be different than the size of the data stored on the data source. This value might differ from COLUMN\_SIZE column for character data. For more information, see [Column Size, Decimal Digits, Transfer Octet Length, and Display Size](../appendixes/column-size-decimal-digits-transfer-octet-length-and-display-size). |
| DECIMAL\_DIGITS (ODBC 1.0) | 7 | Smallint | The decimal digits of the column on the data source. NULL is returned for data types where decimal digits are not applicable. For more information concerning decimal digits, see [Column Size, Decimal Digits, Transfer Octet Length, and Display Size](../appendixes/column-size-decimal-digits-transfer-octet-length-and-display-size). |
| PSEUDO\_COLUMN (ODBC 2.0) | 8 | Smallint | Indicates whether the column is a pseudo-column, such as Oracle ROWID: SQL\_PC\_UNKNOWN SQL\_PC\_NOT\_PSEUDO SQL\_PC\_PSEUDO **Note:** For maximum interoperability, pseudo-columns should not be quoted with the identifier quote character returned by **SQLGetInfo**. |

After the application retrieves values for SQL\_BEST\_ROWID, the application can use these values to reselect that row within the defined scope. The **SELECT** statement is guaranteed to return either no rows or one row.

If an application reselects a row based on the rowid column or columns and the row is not found, the application can assume that the row was deleted or the rowid columns were modified. The opposite is not true: even if the rowid has not changed, the other columns in the row may have changed.

Columns returned for column type SQL\_BEST\_ROWID are useful for applications that need to scroll forward and back within a result set to retrieve the most recent data from a set of rows. The column or columns of the rowid are guaranteed not to change while positioned on that row.

The column or columns of the rowid may remain valid even when the cursor is not positioned on the row; the application can determine this by checking the SCOPE column in the result set.

Columns returned for column type SQL\_ROWVER are useful for applications that need the ability to check whether any columns in a given row have been updated while the row was reselected using the rowid. For example, after reselecting a row using rowid, the application can compare the previous values in the SQL\_ROWVER columns to the ones just fetched. If the value in a SQL\_ROWVER column differs from the previous value, the application can alert the user that data on the display has changed.

## Scope of this slice

`SQLSpecialColumns` is **sidecar-backed**: the host forwards `IdentifierType`,
the three name filters, `Scope`, and `Nullable` in a new `get_special_columns`
request, and the backend returns the eight reference columns. The SQL Server
capture is the oracle only for the call's **shape**: return codes, `SQLSTATE`s,
the option values, filter behavior, sequence rules, and the result-set
columns. The captured row values (SQL Server's `customer_id`/`order_id`,
`int`, sizes, and `PSEUDO_COLUMN` codes) are **backend-specific and
reference-only**; no scenario matches `result` and the fixture never pins a row
value.

### Argument rules

- `TableName` is required: a null pointer is `SQL_ERROR`/`HY009`. A single null
  `CatalogName` or `SchemaName` leaves that filter unconstrained; a zero-length
  name denotes tables with no catalog/schema or the literal empty table name.
- Under the effective `SQL_FALSE` default (the baseline never sets
  `SQL_ATTR_METADATA_ID`, which is implemented at both scopes in phase 5), all
  three names are **literal value arguments**, not search patterns, and `%`/`_`
  match themselves. Under effective `SQL_TRUE` they are identifiers: a null
  `CatalogName`/`SchemaName` is `HY009` (`CatalogName` included because
  `SQL_CATALOG_NAME` returns `"Y"`), nondelimited text is folded uppercase with
  trailing spaces removed and case-insensitive matching, a `"`-delimited
  string is literal between the delimiters, and `%`/`_` are literal (phase-5
  scenarios `special_columns_metadata_id_true_*`, no capture). `TableName` is
  required and null is `HY009` in both modes.
- `IdentifierType` is `SQL_BEST_ROWID` (1) or `SQL_ROWVER` (2); any other value
  is `HY097` (reference DM). The host validates this before the request and
  returns the same `HY097` directly, a deliberate direct-FFI behavior.
- `Scope` is `SQL_SCOPE_CURROW` (0), `SQL_SCOPE_TRANSACTION` (1), or
  `SQL_SCOPE_SESSION` (2); any other value is `HY098` (DM).
- `Nullable` is `SQL_NO_NULLS` (0) or `SQL_NULLABLE` (1); any other value is
  `HY099` (DM). The host forwards both `Scope` and `Nullable` verbatim.
- A negative name length other than `SQL_NTS` with a non-null name is `HY090`
  (DM).

### Result-set columns (reference)

Exactly the reference's eight columns, in this order: `SCOPE`, `COLUMN_NAME`,
`DATA_TYPE`, `TYPE_NAME`, `COLUMN_SIZE`, `BUFFER_LENGTH`, `DECIMAL_DIGITS`,
`PSEUDO_COLUMN`, ordered by `SCOPE`. The capture returns `COLUMN_NAME` and
`TYPE_NAME` as `SQL_WVARCHAR` (128) where the reference says `varchar`, and
`DATA_TYPE`, `DECIMAL_DIGITS`, and `PSEUDO_COLUMN` as `SQL_SMALLINT`; the host
installs the backend's `Result` unchanged.

### Host behavior to pin

- A negative name length other than `SQL_NTS` with a non-null name is `HY090`.
- `HY009` applies when `TableName` is a null pointer.
- An open cursor is `SQL_ERROR`/`24000` checked before any state change; the
  open cursor is not replaced or closed.
- A successful call installs the reply's `Result`/`Page` and opens a cursor,
  clears prepared state (a following `SQLExecute` is `HY010`), and later
  metadata/fetch read the catalog IRD/page.
- A successful call with no matching columns is `SQL_SUCCESS` with an open,
  empty cursor (`SQLFetch` is `SQL_NO_DATA`).
- A stale or disconnected handle is `SQL_INVALID_HANDLE` (D1); a null handle is
  DM-screened and never reaches the driver.

## Scenarios

All scenarios live in
`tools/sqlserver-baseline/Scenarios/SpecialColumnsScenarios.cs`
(`Scenarios.SpecialColumns`), appended after `Scenarios.ColumnPrivileges` in
`Catalog.All`. `ScenarioContext.GetSpecialColumns` records the identifier,
filter, scope, and nullability symbols in the step args and, on success, reads
the eight-column result set outside the recorded steps into a summary that no
scenario matches.

- `sql_special_columns_best_rowid_customers` — `SQL_BEST_ROWID`, null
  catalog/schema, `"customers"`, `SQL_SCOPE_CURROW`, `SQL_NO_NULLS`: the
  baseline identifier of the first sample table.
- `sql_special_columns_best_rowid_orders` — the second sample table's
  identifier.
- `sql_special_columns_rowver` — `SQL_ROWVER` on `"customers"`: the
  automatically-updated-column form.
- `sql_special_columns_nullable` — `SQL_NULLABLE` on `"customers"`: the other
  `Nullable` value.
- `sql_special_columns_scope_transaction` — `SQL_SCOPE_TRANSACTION`.
- `sql_special_columns_scope_session` — `SQL_SCOPE_SESSION`.
- `sql_special_columns_catalog` — `CatalogName` `"flex_odbc_test"`: catalog
  match.
- `sql_special_columns_catalog_no_match` — a catalog that does not exist: a
  successful, empty result set.
- `sql_special_columns_schema` — `SchemaName` `"dbo"`: schema match.
- `sql_special_columns_schema_no_match` — a schema that does not exist: a
  successful, empty result set.
- `sql_special_columns_null_vs_empty_names` — `""` catalog and `""` schema:
  the literal empty name, distinct from the null pointer in the base scenarios;
  the cursor is closed between the two calls so the second is not `24000`.
- `sql_special_columns_no_match` — a table that does not exist: a successful,
  empty result set.
- `sql_special_columns_table_percent_literal` — `"c%"`: `%` is literal.
- `sql_special_columns_table_underscore_literal` — `"order_"`: `_` is literal
  (it would match `orders` as a wildcard).
- `sql_special_columns_invalid_identifier_type` — `IdentifierType` 0: DM-screened
  `HY097`.
- `sql_special_columns_invalid_scope` — `Scope` 99: DM-screened `HY098`.
- `sql_special_columns_invalid_nullable` — `Nullable` 99: DM-screened `HY099`.
- `sql_special_columns_open_cursor` — `SQLExecDirect` a SELECT (cursor open, no
  fetch), then call: `24000`.
- `sql_special_columns_after_prepare` — prepare a SELECT, call,
  `SQLCloseCursor`, `SQLExecute`: the prepared state was cleared (`HY010`).
- `sql_special_columns_then_metadata` — call (cursor left untouched), then
  `SQLNumResultCols` and `SQLDescribeCol` on the eight reference columns.
- `sql_special_columns_then_fetch` — call (cursor left untouched), then
  `SQLFetch` and `SQLGetData` for column 1.
- `sql_special_columns_negative_length` — `NameLength3` `-5`: `HY090`.
- `sql_special_columns_null_table` — null `TableName`: `HY009`.
- `sql_special_columns_null_handle` — `SQLSpecialColumns(NULL, ...)`:
  DM-screened.
- `sql_special_columns_stale_handle` — `SQLFreeHandle(STMT)` then call:
  DM-screened use after free.
- `sql_special_columns_after_disconnect` — `SQLDisconnect` then call: D1
  invalidation (`SQL_INVALID_HANDLE`).

## Expected outcomes

Captured from the SQL Server ODBC driver through the Windows Driver Manager.
`Match` is the fixture's matcher policy; `result` is never matched.

Capture status: each scenario below was captured individually with
`--scenario ... --out` and the values match this table. The **full** baseline
regeneration (`functions --no-load` with no filter) is blocked by a
pre-existing crash in the unrelated `copy_desc_stale_target` scenario: the
Windows Driver Manager faults inside native `SQLCopyDesc` when a freed
descriptor handle is reused after many earlier scenarios, and the run aborts.
That scenario captures `SQL_INVALID_HANDLE` when run alone; a direct-DLL
invocation of the same full run can hang in Windows Error Reporting. Its
checked-in record is unchanged. With architect approval the 26 individually
captured records were appended mechanically in catalog order, preserving every
existing record (pure insertion: `git diff --numstat` shows 4745 insertions and
0 deletions), and the harness now passes.

| Scenario | Call | Return | SQLSTATE | Match | Classification |
|---|---|---|---|---|---|
| `sql_special_columns_best_rowid_customers` | `SQLSpecialColumns` (BEST_ROWID, `customers`, CURROW, NO_NULLS) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_special_columns_best_rowid_orders` | `SQLSpecialColumns` (BEST_ROWID, `orders`, CURROW, NO_NULLS) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_special_columns_rowver` | `SQLSpecialColumns` (ROWVER, `customers`) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_special_columns_nullable` | `SQLSpecialColumns` (BEST_ROWID, `customers`, NULLABLE) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_special_columns_scope_transaction` | `SQLSpecialColumns` (BEST_ROWID, `customers`, TRANSACTION) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_special_columns_scope_session` | `SQLSpecialColumns` (BEST_ROWID, `customers`, SESSION) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_special_columns_catalog` | `SQLSpecialColumns` (`flex_odbc_test`, `customers`) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_special_columns_catalog_no_match` | `SQLSpecialColumns` (bad catalog) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_special_columns_schema` | `SQLSpecialColumns` (`dbo`, `customers`) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_special_columns_schema_no_match` | `SQLSpecialColumns` (bad schema) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_special_columns_null_vs_empty_names` | `SQLSpecialColumns` (`""` catalog) | `SQL_SUCCESS` | — | return | flex / portable |
| | `SQLCloseCursor` | `SQL_SUCCESS` | — | return | |
| | `SQLSpecialColumns` (`""` schema) | `SQL_SUCCESS` | — | return | |
| `sql_special_columns_no_match` | `SQLSpecialColumns` (bad table) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_special_columns_table_percent_literal` | `SQLSpecialColumns` (`c%`) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_special_columns_table_underscore_literal` | `SQLSpecialColumns` (`order_`) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_special_columns_invalid_identifier_type` | `SQLSpecialColumns` (IdentifierType 0) | `SQL_ERROR` | `HY097` | return, sql_state | flex / dm |
| `sql_special_columns_invalid_scope` | `SQLSpecialColumns` (Scope 99) | `SQL_ERROR` | `HY098` | return, sql_state | flex / dm |
| `sql_special_columns_invalid_nullable` | `SQLSpecialColumns` (Nullable 99) | `SQL_ERROR` | `HY099` | return, sql_state | flex / dm |
| `sql_special_columns_open_cursor` | `SQLExecDirect` | `SQL_SUCCESS` | — | return | flex / portable |
| | `SQLSpecialColumns` | `SQL_ERROR` | `24000` | return, sql_state | |
| `sql_special_columns_after_prepare` | `SQLPrepare` | `SQL_SUCCESS` | — | return | flex / portable |
| | `SQLSpecialColumns` | `SQL_SUCCESS` | — | return | |
| | `SQLCloseCursor` | `SQL_SUCCESS` | — | return | |
| | `SQLExecute` | `SQL_ERROR` | `HY010` | return, sql_state | |
| `sql_special_columns_then_metadata` | `SQLSpecialColumns` | `SQL_SUCCESS` | — | return | flex / portable |
| | `SQLNumResultCols` | `SQL_SUCCESS` | — | return | |
| | `SQLDescribeCol` 1–8 | `SQL_SUCCESS` | — | return | |
| `sql_special_columns_then_fetch` | `SQLSpecialColumns` | `SQL_SUCCESS` | — | return | flex / portable |
| | `SQLFetch` | `SQL_SUCCESS` | — | return | |
| | `SQLGetData` col 1 | `SQL_SUCCESS` | — | return | |
| `sql_special_columns_negative_length` | `SQLSpecialColumns` (`NameLength3` -5) | `SQL_ERROR` | `HY090` | return, sql_state | flex / dm |
| `sql_special_columns_null_table` | `SQLSpecialColumns` (null table) | `SQL_ERROR` | `HY009` | return, sql_state | flex / dm |
| `sql_special_columns_null_handle` | `SQLSpecialColumns(NULL, ...)` | `SQL_INVALID_HANDLE` | — | return | flex / dm |
| `sql_special_columns_stale_handle` | `SQLFreeHandle(STMT)` | `SQL_SUCCESS` | — | return | flex / dm |
| | `SQLSpecialColumns` | `SQL_INVALID_HANDLE` | — | return | |
| `sql_special_columns_after_disconnect` | `SQLDisconnect` | `SQL_SUCCESS` | — | return, sql_state | flex / portable |
| | `SQLSpecialColumns` | `SQL_INVALID_HANDLE` | — | return, sql_state | |

Captured values recorded for reference only (never matched):

| Scenario | Captured result |
|---|---|
| `sql_special_columns_best_rowid_customers` | 8 columns; 1 row: `SCOPE` 0, `customer_id`, `DATA_TYPE` 4, `int`, `COLUMN_SIZE` 10, `BUFFER_LENGTH` 4, `DECIMAL_DIGITS` 0, `PSEUDO_COLUMN` 1 |
| `sql_special_columns_best_rowid_orders` | 8 columns; 1 row: `SCOPE` 0, `order_id`, `DATA_TYPE` 4, `int`, `COLUMN_SIZE` 10, `BUFFER_LENGTH` 4, `DECIMAL_DIGITS` 0, `PSEUDO_COLUMN` 1 |
| `sql_special_columns_rowver` | 8 columns; 0 rows |
| `sql_special_columns_nullable` | 8 columns; 1 row (`customer_id`) |
| `sql_special_columns_scope_transaction` | 8 columns; 0 rows (SQL Server does not support this scope, so the rowset is empty) |
| `sql_special_columns_scope_session` | 8 columns; 0 rows (SQL Server does not support this scope, so the rowset is empty) |
| `sql_special_columns_catalog` | 8 columns; 1 row (`customer_id`) |
| `sql_special_columns_catalog_no_match` | 8 columns; 0 rows |
| `sql_special_columns_schema` | 8 columns; 1 row (`customer_id`) |
| `sql_special_columns_schema_no_match` | 8 columns; 0 rows |
| `sql_special_columns_null_vs_empty_names` | `""` catalog: `SQL_SUCCESS`, 8 columns, 0 rows; `SQLCloseCursor` `SQL_SUCCESS`; `""` schema: `SQL_SUCCESS`, 8 columns, 0 rows |
| `sql_special_columns_no_match` | 8 columns; 0 rows |
| `sql_special_columns_table_percent_literal` | 8 columns; 0 rows (literal `c%`) |
| `sql_special_columns_table_underscore_literal` | 8 columns; 0 rows (literal `order_`) |
| `sql_special_columns_invalid_identifier_type` | `[Microsoft][ODBC Driver Manager] Column type out of range`; capture origin `driver` |
| `sql_special_columns_invalid_scope` | `[Microsoft][ODBC Driver Manager] Scope type out of range`; capture origin `driver` |
| `sql_special_columns_invalid_nullable` | `[Microsoft][ODBC Driver Manager] Nullable type out of range`; capture origin `driver` |
| `sql_special_columns_open_cursor` | `[Microsoft][ODBC SQL Server Driver]Invalid cursor state` |
| `sql_special_columns_after_prepare` | `SQLExecute` `HY010`, `[Microsoft][ODBC Driver Manager] Function sequence error`, capture origin `driver` |
| `sql_special_columns_then_metadata` | `SQLNumResultCols` 8; `SQLDescribeCol` 1–8 all `SQL_SUCCESS`: `SCOPE` smallint, `COLUMN_NAME`/`TYPE_NAME` `SQL_WVARCHAR` 128, `DATA_TYPE` smallint, `COLUMN_SIZE`/`BUFFER_LENGTH` integer, `DECIMAL_DIGITS`/`PSEUDO_COLUMN` smallint |
| `sql_special_columns_then_fetch` | `SQLFetch` `SQL_SUCCESS`; `SQLGetData` column 1 `SQL_C_CHAR` `SQL_SUCCESS`, indicator 1, text `"0"` |
| `sql_special_columns_negative_length` | `[Microsoft][ODBC Driver Manager] Invalid string or buffer length`; capture origin `driver` |
| `sql_special_columns_null_table` | `[Microsoft][ODBC Driver Manager] Invalid use of null pointer`; capture origin `driver` |
| `sql_special_columns_null_handle` | `SQL_INVALID_HANDLE`, origin `dm` |
| `sql_special_columns_stale_handle` | `SQL_INVALID_HANDLE`, origin `dm` |
| `sql_special_columns_after_disconnect` | `SQL_INVALID_HANDLE`, origin `dm` |

## Replay plan

- **`DriverApi` surface.** Add a `special_columns(statement, identifier_type,
  catalog, schema, table, scope, nullable)` method named after the entrypoint
  (`SQLSpecialColumns` → `special_columns`), with each name represented by the
  existing `FilterArg` decoding so a null pointer, a NUL-terminated buffer, and
  an explicit length can be passed, and the identifier/scope/nullability
  values decoded from the recorded symbols.
- **Call decoding.** The handle is `"stmt"`/`"null"`; a null handle is
  DM-screened and never reaches the driver, and the capture records
  `SQL_INVALID_HANDLE` with origin `dm`. The three filters decode from
  `catalog`/`schema`/`table` (with the recorded `*Text`/`*Length`);
  `identifierType` is `SQL_BEST_ROWID`/`SQL_ROWVER`, `scope` is
  `SQL_SCOPE_CURROW`/`SQL_SCOPE_TRANSACTION`/`SQL_SCOPE_SESSION`, and
  `nullable` is `SQL_NO_NULLS`/`SQL_NULLABLE`. No result summary is needed:
  the fixture matches only `return`/`sql_state`; the recorded `result` is
  reference-only. Later metadata/fetch steps read the cursor through the
  existing methods.
- **Registry.** `"SQLSpecialColumns"` is added to `KNOWN_CALLS` in
  `test-harness/src/function_baseline_replay.rs` and is deliberately **not** in
  `SUPPORTED_CALLS` in the fixture commit. When the entrypoint lands, add it to
  `SUPPORTED_CALLS` with an `execute_step` arm.
- **`PENDING_REPLAY`.** No explicit entries are added. The 19 flex/portable
  scenarios are auto-pending on the missing replay mapping (the
  `classify_scenario` reason: `call 'SQLSpecialColumns' has no replay mapping
  yet`);
  the seven `dm` scenarios never replay. The harness tests stay green with the
  merged baseline (53 passed, 0 failed).
- **Golden list.** When the mapping lands and the 19 flex/portable scenarios go
  green, add
  them to `replayable_scenarios_are_the_expected_set` in
  `test-harness/src/function_baseline_replay.rs` in the same commit; that test
  deliberately fails until the new replayable set is acknowledged.
- **Assertions.** `step_matches`; `match` is `["return"]` for every successful
  call and `["return", "sql_state"]` for the `HY009`, `HY090`, `24000`,
  `HY010`, and `HY097`/`HY098`/`HY099` errors and for the `SQL_INVALID_HANDLE`
  after-disconnect step. No `result` field is matched.
- **Value policy.** The fixture never pins a column name, type name, size, or
  `PSEUDO_COLUMN` code. The mock and CSV samples expose the sample catalog
  columns and pin their values in their own test layers.

Per-scenario replay outcome:

| Scenario | Now | After `SQLSpecialColumns` lands |
|---|---|---|
| `sql_special_columns_best_rowid_customers` | pending (no mapping) | green (non-empty cursor) |
| `sql_special_columns_best_rowid_orders` | pending | green (non-empty cursor) |
| `sql_special_columns_rowver` | pending | green (empty cursor) |
| `sql_special_columns_nullable` | pending | green (non-empty cursor) |
| `sql_special_columns_scope_transaction` | pending | green (empty cursor) |
| `sql_special_columns_scope_session` | pending | green (empty cursor) |
| `sql_special_columns_catalog` | pending | green (non-empty cursor) |
| `sql_special_columns_catalog_no_match` | pending | green (empty cursor) |
| `sql_special_columns_schema` | pending | green (non-empty cursor) |
| `sql_special_columns_schema_no_match` | pending | green (empty cursor) |
| `sql_special_columns_null_vs_empty_names` | pending | green (empty cursor both calls) |
| `sql_special_columns_no_match` | pending | green (empty cursor) |
| `sql_special_columns_table_percent_literal` | pending | green (empty cursor) |
| `sql_special_columns_table_underscore_literal` | pending | green (empty cursor) |
| `sql_special_columns_open_cursor` | pending | green (`SQL_ERROR`/`24000`) |
| `sql_special_columns_after_prepare` | pending | green (`SQLExecute` `HY010`) |
| `sql_special_columns_then_metadata` | pending | green (metadata reads the catalog IRD) |
| `sql_special_columns_then_fetch` | pending | green (fetch/get-data read the catalog page) |
| `sql_special_columns_after_disconnect` | pending | green (`SQL_INVALID_HANDLE`) |
| `sql_special_columns_invalid_identifier_type` | never replays (dm) | never replays; host-only test pins `HY097` |
| `sql_special_columns_invalid_scope` | never replays (dm) | never replays; the host forwards Scope |
| `sql_special_columns_invalid_nullable` | never replays (dm) | never replays; the host forwards Nullable |
| `sql_special_columns_negative_length` | never replays (dm) | never replays; host-only test pins `HY090` |
| `sql_special_columns_null_table` | never replays (dm) | never replays; host-only test pins `HY009` |
| `sql_special_columns_null_handle` | never replays (dm) | never replays; host-only test pins `SQL_INVALID_HANDLE` |
| `sql_special_columns_stale_handle` | never replays (dm) | never replays; host-only test pins `SQL_INVALID_HANDLE` |

## Conflicts / pending

- **No reference/capture conflict.** The required-`TableName` `HY009`, the
  literal-name behavior, the empty-result-set rule, the open-cursor `24000`,
  and the prepared-state clearing all agree between the reference and the
  capture.
- **`HY097` is DM in the reference and a deliberate direct-FFI host check.**
  The approved host validation rejects an `IdentifierType` other than
  `SQL_BEST_ROWID`/`SQL_ROWVER` with `SQL_ERROR`/`HY097` before any request, so
  a direct-FFI caller sees the same SQLSTATE the Driver Manager produces. The
  invalid-value scenarios stay `portability = "dm"`.
- **SQL Server returns wide character columns.** `COLUMN_NAME` and `TYPE_NAME`
  are `SQL_WVARCHAR` where the reference says `varchar`. This is a permitted
  driver-defined metadata choice, not a capture/reference conflict.
- **Captured rows are not portable.** SQL Server returns its own column names,
  type names, sizes, and pseudo-column codes. The helper records them for
  reference; none of it is matched.
- **Pending replay dependency.** The 19 flex/portable scenarios stay
  auto-pending until the host entrypoint, replay mapping, mock, and sample
  backends land. No explicit `PENDING_REPLAY` entry and no `docs/archive/deferred.md`
  entry are added for them (the `SQLStatistics` fixture precedent).
