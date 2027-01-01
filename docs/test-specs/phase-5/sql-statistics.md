# SQLStatistics (Phase 5)

## Reference

- [SQLStatistics function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlstatistics-function?view=sql-server-ver17)
  — syntax, the nine arguments, the `Unique`/`Reserved` options, the required
  `TableName` `HY009`, the literal-name rule, and the 13-column result set.
- [Arguments in Catalog Functions](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/arguments-in-catalog-functions?view=sql-server-ver17)
  — `SQL_ATTR_METADATA_ID` `SQL_FALSE` (the default) makes these ordinary
  argument values; `SQL_TRUE` makes all three identifier arguments.
- `um/sql.h` and `um/sqlext.h` (Windows SDK 10.0.26100.0) — `SQL_NTS` (-3),
  `SQL_INDEX_UNIQUE` (0), `SQL_INDEX_ALL` (1), `SQL_QUICK` (0), `SQL_ENSURE`
  (1), and the ANSI entrypoint signature.

ANSI `SQLStatistics` only. `SQLStatisticsW` is a **separate later Phase 5 PR**
under D18 and is out of scope for this slice; this fixture adds no wide export
and no wide scenario.

## Reference digest

Verbatim from the page above. Do not paraphrase.

### Syntax

```cpp
SQLRETURN SQLStatistics(
     SQLHSTMT        StatementHandle ,
     SQLCHAR *       CatalogName ,
     SQLSMALLINT     NameLength1 ,
     SQLCHAR *       SchemaName ,
     SQLSMALLINT     NameLength2 ,
     SQLCHAR *       TableName ,
     SQLSMALLINT     NameLength3 ,
     SQLUSMALLINT    Unique ,
     SQLUSMALLINT    Reserved);
```

### Arguments

#### *StatementHandle*

[Input] Statement handle.

#### *CatalogName*

[Input] Catalog name. If a driver supports catalogs for some tables but not for others, such as when the driver retrieves data from different DBMSs, an empty string (`""`) indicates those tables that don't have catalogs. *CatalogName* can't contain a string search pattern.

If the `SQL_ATTR_METADATA_ID` statement attribute is set to `SQL_TRUE`, *CatalogName* is treated as an identifier and its case isn't significant. If it's `SQL_FALSE`, *CatalogName* is an ordinary argument; it's treated literally, and its case is significant. For more information, see [Arguments in Catalog Functions](../develop-app/arguments-in-catalog-functions).

#### *NameLength1*

[Input] Length in characters of *CatalogName*.

#### *SchemaName*

[Input] Schema name. If a driver supports schemas for some tables but not for others, such as when the driver retrieves data from different DBMSs, an empty string (`""`) indicates those tables that don't have schemas. *SchemaName* can't contain a string search pattern.

If the `SQL_ATTR_METADATA_ID` statement attribute is set to `SQL_TRUE`, *SchemaName* is treated as an identifier and its case isn't significant. If it's `SQL_FALSE`, *SchemaName* is an ordinary argument; it's treated literally, and its case is significant.

#### *NameLength2*

[Input] Length in characters of *SchemaName*.

#### *TableName*

[Input] Table name. This argument can't be a null pointer. *TableName* can't contain a string search pattern.

If the `SQL_ATTR_METADATA_ID` statement attribute is set to `SQL_TRUE`, *TableName* is treated as an identifier and its case isn't significant. If it's `SQL_FALSE`, *TableName* is an ordinary argument; it's treated literally, and its case is significant.

#### *NameLength3*

[Input] Length in characters of *TableName*.

#### *Unique*

[Input] Type of index: `SQL_INDEX_UNIQUE` or `SQL_INDEX_ALL`.

#### *Reserved*

[Input] Indicates the importance of the `CARDINALITY` and `PAGES` columns in the result set. The following options affect the return of the `CARDINALITY` and `PAGES` columns only; index information is returned even if `CARDINALITY` and `PAGES` aren't returned.

`SQL_ENSURE` requests that the driver unconditionally retrieves the statistics. (Drivers that conform only to the Open Group standard and don't support ODBC extensions won't be able to support `SQL_ENSURE`.)

`SQL_QUICK` requests that the driver retrieves the `CARDINALITY` and `PAGES` only if they're readily available from the server. In this case, the driver doesn't ensure that the values are current. (Applications that are written to the Open Group standard will always get `SQL_QUICK` behavior from ODBC *3.x*-compliant drivers.)

### Returns

`SQL_SUCCESS`, `SQL_SUCCESS_WITH_INFO`, `SQL_STILL_EXECUTING`, `SQL_ERROR`, or `SQL_INVALID_HANDLE`.

### SQLSTATE (Diagnostics)

When `SQLStatistics` returns `SQL_ERROR` or `SQL_SUCCESS_WITH_INFO`, an associated `SQLSTATE` value can be obtained by calling `SQLGetDiagRec` with a *HandleType* of `SQL_HANDLE_STMT` and a *Handle* of *StatementHandle*. The following table lists the `SQLSTATE` values typically returned by `SQLStatistics` and explains each one in the context of this function; the notation `(DM)` precedes the descriptions of each `SQLSTATE` returned by the Driver Manager. The return code associated with each `SQLSTATE` value is `SQL_ERROR`, unless noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| `01000` | General warning | Driver-specific informational message. (Function returns `SQL_SUCCESS_WITH_INFO`.) |
| `08S01` | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| `24000` | Invalid cursor state | A cursor was open on the *StatementHandle*, and `SQLFetch` or `SQLFetchScroll` had been called. This error is returned by the Driver Manager if `SQLFetch` or `SQLFetchScroll` hasn't returned `SQL_NO_DATA` and is returned by the driver if `SQLFetch` or `SQLFetchScroll` has returned `SQL_NO_DATA`.A cursor was open on the *StatementHandle*, but `SQLFetch` or `SQLFetchScroll` hadn't been called. |
| `40001` | Serialization failure | The transaction was rolled back because of a resource deadlock with another transaction. |
| `40003` | Statement completion unknown | The associated connection failed during the execution of this function, and the state of the transaction can't be determined. |
| `HY000` | General error | An error occurred for which there was no specific `SQLSTATE` and for which no implementation-specific `SQLSTATE` was defined. The error message returned by `SQLGetDiagRec` in the `*\*MessageText*` buffer describes the error and its cause. |
| `HY001` | Memory allocation error | The driver was unable to allocate memory that is required to support execution or completion of the function. |
| `HY008` | Operation canceled | Asynchronous processing was enabled for the *StatementHandle*. The function was called, and before it completed execution, `SQLCancel` or `SQLCancelHandle` was called on the *StatementHandle*, and then the function was called again on the *StatementHandle*.The function was called, and before it completed execution, `SQLCancel` or `SQLCancelHandle` was called on the *StatementHandle* from a different thread in a multithread application. |
| `HY009` | Invalid use of null pointer | The *TableName* argument was a null pointer.The `SQL_ATTR_METADATA_ID` statement attribute was set to `SQL_TRUE`, the *CatalogName* argument was a null pointer, and the `SQL_CATALOG_NAME`*InfoType* returns that catalog names are supported.(DM) The `SQL_ATTR_METADATA_ID` statement attribute was set to `SQL_TRUE`, and the *SchemaName* argument was a null pointer. |
| `HY010` | Function sequence error | (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. This asynchronous function was still executing when the `SQLStatistics` function was called.(DM) `SQLExecute`, `SQLExecDirect`, or `SQLMoreResults` was called for the *StatementHandle* and returned `SQL_PARAM_DATA_AVAILABLE`. This function was called before data was retrieved for all streamed parameters.(DM) An asynchronously executing function (not this one) was called for the *StatementHandle* and was still executing when this function was called.(DM) `SQLExecute`, `SQLExecDirect`, `SQLBulkOperations`, or `SQLSetPos` was called for the *StatementHandle* and returned `SQL_NEED_DATA`. This function was called before data was sent for all data-at-execution parameters or columns. |
| `HY013` | Memory management error | The function call couldn't be processed because the underlying memory objects couldn't be accessed, possibly because of low memory conditions. |
| `HY090` | Invalid string or buffer length | (DM) The value of one of the name length arguments was less than 0 but not equal to `SQL_NTS`.The value of one of the name length arguments exceeded the maximum length value for the corresponding name. |
| `HY100` | Uniqueness option type out of range | (DM) An invalid *Unique* value was specified. |
| `HY101` | Accuracy option type out of range | (DM) An invalid *Reserved* value was specified. |
| `HY117` | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see [SQLEndTran Function](sqlendtran-function). |
| `HYC00` | Optional feature not implemented | A catalog was specified, and the driver or data source doesn't support catalogs.A schema was specified, and the driver or data source doesn't support schemas.The combination of the current settings of the `SQL_ATTR_CONCURRENCY` and `SQL_ATTR_CURSOR_TYPE` statement attributes wasn't supported by the driver or data source.The `SQL_ATTR_USE_BOOKMARKS` statement attribute was set to `SQL_UB_VARIABLE`, and the `SQL_ATTR_CURSOR_TYPE` statement attribute was set to a cursor type for which the driver doesn't support bookmarks. |
| `HYT00` | Timeout expired | The query timeout period expired before the data source returned the requested result set. The timeout period is set through `SQLSetStmtAttr`, `SQL_ATTR_QUERY_TIMEOUT`. |
| `HYT01` | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through `SQLSetConnectAttr`, `SQL_ATTR_CONNECTION_TIMEOUT`. |
| `IM001` | Driver doesn't support this function | (DM) The driver associated with the *StatementHandle* doesn't support the function. |
| `IM017` | Polling is disabled in asynchronous notification mode | Whenever the notification model is used, polling is disabled. |
| `IM018` | `SQLCompleteAsync` hasn't been called to complete the previous asynchronous operation on this handle. | If the previous function call on the handle returns `SQL_STILL_EXECUTING` and if notification mode is enabled, `SQLCompleteAsync` must be called on the handle to do post-processing and complete the operation. |

### Comments (arguments and result set)

`SQLStatistics` returns information about a single table as a standard result set, ordered by `NON_UNIQUE`, `TYPE`, `INDEX_QUALIFIER`, `INDEX_NAME`, and `ORDINAL_POSITION`. The result set combines statistics information (in the `CARDINALITY` and `PAGES` columns of the result set) for the table with information about each index. For information about how this information might be used, see [Uses of Catalog Data](../develop-app/uses-of-catalog-data).

To determine the actual lengths of the `TABLE_CAT`, `TABLE_SCHEM`, `TABLE_NAME`, and `COLUMN_NAME` columns, an application can call `SQLGetInfo` with the `SQL_MAX_CATALOG_NAME_LEN`, `SQL_MAX_SCHEMA_NAME_LEN`, `SQL_MAX_TABLE_NAME_LEN`, and `SQL_MAX_COLUMN_NAME_LEN` options.

Note

For more information about the general use, arguments, and returned data of ODBC catalog functions, see [Catalog Functions](../develop-app/catalog-functions).

The following columns have been renamed for ODBC *3.x*. The column name changes don't affect backward compatibility because applications bind by column number.

| ODBC 2.0 column | ODBC*3.x*column |
| --- | --- |
| `TABLE_QUALIFIER` | `TABLE_CAT` |
| `TABLE_OWNER` | `TABLE_SCHEM` |
| `SEQ_IN_INDEX` | `ORDINAL_POSITION` |
| `COLLATION` | `ASC_OR_DESC` |

The following table lists the columns in the result set. Additional columns beyond column 13 (`FILTER_CONDITION`) can be defined by the driver. An application should gain access to driver-specific columns by counting down from the end of the result set instead of specifying an explicit ordinal position. For more information, see [Data Returned by Catalog Functions](../develop-app/data-returned-by-catalog-functions).

| Column name | Column number | Data type | Comments |
| --- | --- | --- | --- |
| `TABLE_CAT` (ODBC 1.0) | 1 | **varchar** | Catalog name of the table to which the statistic or index applies; `NULL` if not applicable to the data source. If a driver supports catalogs for some tables but not for others, such as when the driver retrieves data from different DBMSs, it returns an empty string (`""`) for those tables that don't have catalogs. |
| `TABLE_SCHEM` (ODBC 1.0) | 2 | **varchar** | Schema name of the table to which the statistic or index applies; `NULL` if not applicable to the data source. If a driver supports schemas for some tables but not for others, such as when the driver retrieves data from different DBMSs, it returns an empty string (`""`) for those tables that don't have schemas. |
| `TABLE_NAME` (ODBC 1.0) | 3 | **varchar** not `NULL` | Table name of the table to which the statistic or index applies. |
| `NON_UNIQUE` (ODBC 1.0) | 4 | **smallint** | Indicates whether the index doesn't allow duplicate values:`SQL_TRUE` if the index values can be nonunique.`SQL_FALSE` if the index values must be unique.`NULL` is returned if `TYPE` is `SQL_TABLE_STAT`. |
| `INDEX_QUALIFIER` (ODBC 1.0) | 5 | **varchar** | The identifier that is used to qualify the index name doing a `DROP INDEX`; `NULL` is returned if an index qualifier isn't supported by the data source or if `TYPE` is `SQL_TABLE_STAT`. If a non-null value is returned in this column, it must be used to qualify the index name on a `DROP INDEX` statement; otherwise, the `TABLE_SCHEM` should be used to qualify the index name. |
| `INDEX_NAME` (ODBC 1.0) | 6 | **varchar** | Index name; `NULL` is returned if `TYPE` is `SQL_TABLE_STAT`. |
| `TYPE` (ODBC 1.0) | 7 | **smallint** not `NULL` | Type of information being returned:`SQL_TABLE_STAT` indicates a statistic for the table (in the `CARDINALITY` or `PAGES` column).`SQL_INDEX_BTREE` indicates a B-Tree index.`SQL_INDEX_CLUSTERED` indicates a clustered index.`SQL_INDEX_CONTENT` indicates a content index.`SQL_INDEX_HASHED` indicates a hashed index.`SQL_INDEX_OTHER` indicates another type of index. |
| `ORDINAL_POSITION` (ODBC 1.0) | 8 | **smallint** | Column sequence number in index (starting with 1); `NULL` is returned if `TYPE` is `SQL_TABLE_STAT`. |
| `COLUMN_NAME` (ODBC 1.0) | 9 | **varchar** | Column name. If the column is based on an expression, such as `SALARY + BENEFITS`, the expression is returned; if the expression can't be determined, an empty string is returned. `NULL` is returned if `TYPE` is `SQL_TABLE_STAT`. |
| `ASC_OR_DESC` (ODBC 1.0) | 10 | **char(1)** | Sort sequence for the column: "A" for ascending; "D" for descending; `NULL` is returned if column sort sequence isn't supported by the data source or if `TYPE` is `SQL_TABLE_STAT`. |
| `CARDINALITY` (ODBC 1.0) | 11 | **integer** | Cardinality of table or index; number of rows in table if `TYPE` is `SQL_TABLE_STAT`; number of unique values in the index if `TYPE` isn't `SQL_TABLE_STAT`; `NULL` is returned if the value isn't available from the data source. |
| `PAGES` (ODBC 1.0) | 12 | **integer** | Number of pages used to store the index or table; number of pages for the table if `TYPE` is `SQL_TABLE_STAT`; number of pages for the index if `TYPE` isn't `SQL_TABLE_STAT`; `NULL` is returned if the value isn't available from the data source or if not applicable to the data source. |
| `FILTER_CONDITION` (ODBC 2.0) | 13 | **varchar** | If the index is a filtered index, this is the filter condition, such as `SALARY > 30000`; if the filter condition can't be determined, this is an empty string.`NULL` if the index isn't a filtered index, it can't be determined whether the index is a filtered index, or `TYPE` is `SQL_TABLE_STAT`. |

If the row in the result set corresponds to a table, the driver sets `TYPE` to `SQL_TABLE_STAT` and sets `NON_UNIQUE`, `INDEX_QUALIFIER`, `INDEX_NAME`, `ORDINAL_POSITION`, `COLUMN_NAME`, and `ASC_OR_DESC` to `NULL`. If `CARDINALITY` or `PAGES` aren't available from the data source, the driver sets them to `NULL`.

## Scope of this slice

`SQLStatistics` is **sidecar-backed**, like `SQLTables`/`SQLColumns`/
`SQLPrimaryKeys`/`SQLForeignKeys`: the backend owns the statistics catalog, the
host forwards the three names, `Unique`, and `Reserved` verbatim, and the
backend returns the rows. The SQL Server capture is the oracle only for the
call's **shape**: return codes, `SQLSTATE`s, the two `Unique` values, the
`Reserved` options, filter behavior, sequence rules, and the result-set
columns. The captured row values (the SQL Server schema, its catalog
`flex_odbc_test`, the `PK_customers`/`PK_orders` indexes, cardinalities, and
pages) are **backend-specific and reference-only**; no scenario matches
`result` and the fixture never pins a row value.

### Argument rules

- `TableName` is required: a null pointer is `SQL_ERROR`/`HY009`. A single null
  `CatalogName` or `SchemaName` leaves that filter unconstrained; a
  zero-length name denotes tables with no catalog/schema or the literal empty
  table name.
- Under the effective `SQL_FALSE` default (the baseline never sets
  `SQL_ATTR_METADATA_ID`, which is implemented at both scopes in phase 5), all
  three names are **literal value arguments**, not search patterns, and `%`/`_`
  match themselves. Under effective `SQL_TRUE` they are identifiers: a null
  `CatalogName`/`SchemaName` is `HY009` (`CatalogName` included because
  `SQL_CATALOG_NAME` returns `"Y"`), nondelimited text is folded uppercase with
  trailing spaces removed and case-insensitive matching, a `"`-delimited
  string is literal between the delimiters, and `%`/`_` are literal (phase-5
  scenarios `statistics_metadata_id_true_*`, no capture). `TableName` is
  required and null is `HY009` in both modes.
- `Unique` is `SQL_INDEX_UNIQUE` (0) or `SQL_INDEX_ALL` (1); any other value is
  `HY100` (DM). `Reserved` is `SQL_QUICK` (0) or `SQL_ENSURE` (1); any other
  value is `HY101` (DM).
- A negative name length other than `SQL_NTS` with a non-null name is `HY090`
  (DM).

### Result-set columns (reference)

Exactly the reference's 13 columns, in this order: `TABLE_CAT`,
`TABLE_SCHEM`, `TABLE_NAME`, `NON_UNIQUE`, `INDEX_QUALIFIER`, `INDEX_NAME`,
`TYPE`, `ORDINAL_POSITION`, `COLUMN_NAME`, `ASC_OR_DESC`, `CARDINALITY`,
`PAGES`, `FILTER_CONDITION`. The capture returns `TABLE_CAT`, `TABLE_SCHEM`,
`TABLE_NAME`, `INDEX_QUALIFIER`, `INDEX_NAME`, and `COLUMN_NAME` as
`SQL_WVARCHAR` (128), `NON_UNIQUE`, `TYPE`, and `ORDINAL_POSITION` as
`SQL_SMALLINT`, `ASC_OR_DESC` as `SQL_CHAR(1)`, `CARDINALITY` and `PAGES` as
`SQL_INTEGER`, and `FILTER_CONDITION` as `SQL_VARCHAR(128)`. The host installs
the backend's `Result` unchanged. A driver may define additional columns
beyond column 13.

### Host behavior to pin

- A negative name length other than `SQL_NTS` with a non-null name is
  `HY090` (reference DM).
- `HY009` applies when `TableName` is a null pointer.
- An open cursor is `SQL_ERROR`/`24000` checked before any state change; the
  open cursor is not replaced or closed.
- A successful call installs the reply's `Result`/`Page` and opens a cursor,
  clears prepared state (a following `SQLExecute` is `HY010`), and later
  metadata/fetch read the catalog IRD/page.
- A stale or disconnected handle is `SQL_INVALID_HANDLE` (D1); a null handle is
  DM-screened and never reaches the driver.

## Scenarios

All scenarios live in `tools/sqlserver-baseline/Scenarios/StatisticsScenarios.cs`
(`Scenarios.Statistics`), appended after `Scenarios.ForeignKeys` in
`Catalog.All`. `ScenarioContext.GetStatistics` records each filter's kind and
the `Unique`/`Reserved` symbols in the step args and, on success, reads the
13-column result set outside the recorded steps into a summary that no
scenario matches.

- `sql_statistics_table` — `TableName` `"customers"` (`SQL_NTS`), catalog/schema
  null, `SQL_INDEX_ALL`, `SQL_QUICK`: the baseline result set.
- `sql_statistics_table_orders` — `TableName` `"orders"`: the second sample
  table's table statistic and primary-key index.
- `sql_statistics_unique_only` — `TableName` `"customers"` with
  `SQL_INDEX_UNIQUE`: the unique-index form of `Unique`.
- `sql_statistics_reserved_ensure` — `TableName` `"customers"` with
  `SQL_ENSURE`: the other `Reserved` option.
- `sql_statistics_table_percent_literal` — `TableName` `"c%"`: `%` is literal,
  so a successful empty result.
- `sql_statistics_table_underscore_literal` — `TableName` `"order_"`: `_` is
  literal, so a successful empty result (it would match `orders` as a
  wildcard).
- `sql_statistics_schema` — `SchemaName` `"dbo"` with `TableName`
  `"customers"`: schema match.
- `sql_statistics_schema_no_match` — `SchemaName`
  `"no_such_schema_xyz"`: a successful, empty result set.
- `sql_statistics_catalog` — `CatalogName` `"flex_odbc_test"` with `TableName`
  `"customers"`: catalog match.
- `sql_statistics_catalog_no_match` — `CatalogName` `"no_such_catalog_xyz"`:
  a successful, empty result set.
- `sql_statistics_no_match` — `TableName` `"no_such_table_xyz"`: a successful,
  empty result set.
- `sql_statistics_all` — all three names null: the required-`TableName`
  `HY009`.
- `sql_statistics_null_vs_empty` — null `TableName` (`HY009`), then `""`
  (`SQL_NTS`, successful empty).
- `sql_statistics_negative_length` — `TableName` `"customers"` with an
  explicit `NameLength3` of `-5`: `HY090`.
- `sql_statistics_open_cursor` — `SQLExecDirect` a SELECT (cursor open, no
  fetch), then call with a valid table: `24000`.
- `sql_statistics_after_prepare` — prepare a SELECT, call, `SQLCloseCursor`,
  `SQLExecute`: shows the prepared state was cleared (`HY010`).
- `sql_statistics_then_metadata` — call (cursor left untouched), then
  `SQLNumResultCols` and `SQLDescribeCol` on the 13 reference columns.
- `sql_statistics_then_fetch` — call (cursor left untouched), then `SQLFetch`
  and `SQLGetData` for column 1.
- `sql_statistics_after_disconnect` — `SQLDisconnect` then call: D1
  invalidation (`SQL_INVALID_HANDLE`).
- `sql_statistics_stale_handle` — `SQLFreeHandle(STMT)` then call:
  DM-screened use after free.
- `sql_statistics_null_handle` — `SQLStatistics(NULL, ...)`: DM-screened.

## Expected outcomes

Captured from the SQL Server ODBC driver through the Windows Driver Manager.
`Match` is the fixture's matcher policy; `result` is never matched.

| Scenario | Call | Return | SQLSTATE | Match | Classification |
|---|---|---|---|---|---|
| `sql_statistics_table` | `SQLStatistics` (`customers`, ALL, QUICK) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_statistics_table_orders` | `SQLStatistics` (`orders`, ALL, QUICK) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_statistics_unique_only` | `SQLStatistics` (`customers`, UNIQUE, QUICK) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_statistics_reserved_ensure` | `SQLStatistics` (`customers`, ALL, ENSURE) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_statistics_table_percent_literal` | `SQLStatistics` (`c%`) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_statistics_table_underscore_literal` | `SQLStatistics` (`order_`) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_statistics_schema` | `SQLStatistics` (`dbo`, `customers`) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_statistics_schema_no_match` | `SQLStatistics` (bad schema) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_statistics_catalog` | `SQLStatistics` (`flex_odbc_test`, `customers`) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_statistics_catalog_no_match` | `SQLStatistics` (bad catalog) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_statistics_no_match` | `SQLStatistics` (bad table) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_statistics_all` | `SQLStatistics` (all names null) | `SQL_ERROR` | `HY009` | return, sql_state | flex / dm |
| `sql_statistics_null_vs_empty` | `SQLStatistics` (null table) | `SQL_ERROR` | `HY009` | return, sql_state | flex / dm |
| | `SQLStatistics` (`""` table) | `SQL_SUCCESS` | — | return | |
| `sql_statistics_negative_length` | `SQLStatistics` (`NameLength3` -5) | `SQL_ERROR` | `HY090` | return, sql_state | flex / dm |
| `sql_statistics_open_cursor` | `SQLExecDirect` | `SQL_SUCCESS` | — | return | flex / portable |
| | `SQLStatistics` | `SQL_ERROR` | `24000` | return, sql_state | |
| `sql_statistics_after_prepare` | `SQLPrepare` | `SQL_SUCCESS` | — | return | flex / portable |
| | `SQLStatistics` | `SQL_SUCCESS` | — | return | |
| | `SQLCloseCursor` | `SQL_SUCCESS` | — | return | |
| | `SQLExecute` | `SQL_ERROR` | `HY010` | return, sql_state | |
| `sql_statistics_then_metadata` | `SQLStatistics` | `SQL_SUCCESS` | — | return | flex / portable |
| | `SQLNumResultCols` | `SQL_SUCCESS` | — | return | |
| | `SQLDescribeCol` 1–13 | `SQL_SUCCESS` | — | return | |
| `sql_statistics_then_fetch` | `SQLStatistics` | `SQL_SUCCESS` | — | return | flex / portable |
| | `SQLFetch` | `SQL_SUCCESS` | — | return | |
| | `SQLGetData` col 1 | `SQL_SUCCESS` | — | return | |
| `sql_statistics_after_disconnect` | `SQLDisconnect` | `SQL_SUCCESS` | — | return, sql_state | flex / portable |
| | `SQLStatistics` | `SQL_INVALID_HANDLE` | — | return, sql_state | |
| `sql_statistics_stale_handle` | `SQLFreeHandle(STMT)` | `SQL_SUCCESS` | — | return | flex / dm |
| | `SQLStatistics` | `SQL_INVALID_HANDLE` | — | return | |
| `sql_statistics_null_handle` | `SQLStatistics(NULL, ...)` | `SQL_INVALID_HANDLE` | — | return | flex / dm |

Captured values recorded for reference only (never matched):

| Scenario | Captured result |
|---|---|
| `sql_statistics_table` | 13 columns; 2 rows: table stat (`TYPE` 0, `CARDINALITY` 6, `PAGES` 1) and `PK_customers` (`NON_UNIQUE` 0, `TYPE` 1, `ORDINAL_POSITION` 1, `customer_id`, `ASC_OR_DESC` `A`) |
| `sql_statistics_table_orders` | 2 rows: table stat (`CARDINALITY` 7, `PAGES` 1) and `PK_orders` (`order_id`) |
| `sql_statistics_unique_only` | 2 rows, the same table stat and `PK_customers`; the table statistic is returned regardless of `Unique` |
| `sql_statistics_reserved_ensure` | 2 rows, the same table stat and `PK_customers` with `CARDINALITY`/`PAGES` present |
| `sql_statistics_table_percent_literal` | 13 columns; 0 rows (literal `c%`) |
| `sql_statistics_table_underscore_literal` | 13 columns; 0 rows (literal `order_`) |
| `sql_statistics_schema` | 2 rows (the sample pair) |
| `sql_statistics_schema_no_match` | 0 rows |
| `sql_statistics_catalog` | 2 rows (the sample pair) |
| `sql_statistics_catalog_no_match` | 0 rows |
| `sql_statistics_no_match` | 0 rows |
| `sql_statistics_all` | `[Microsoft][ODBC Driver Manager] Invalid use of null pointer` |
| `sql_statistics_null_vs_empty` | null table: `HY009`; `""`: 13 columns, 0 rows |
| `sql_statistics_negative_length` | `[Microsoft][ODBC Driver Manager] Invalid string or buffer length` |
| `sql_statistics_open_cursor` | `[Microsoft][ODBC SQL Server Driver]Invalid cursor state` |
| `sql_statistics_after_prepare` | `SQLExecute` `HY010` (message not matched) |
| `sql_statistics_then_metadata` | `SQLNumResultCols` 13; `SQLDescribeCol` 1–13 all `SQL_SUCCESS` |
| `sql_statistics_then_fetch` | first row column 1 is `flex_odbc_test` |
| `sql_statistics_after_disconnect` | `SQL_INVALID_HANDLE`, origin `dm` |
| `sql_statistics_stale_handle` | `SQL_INVALID_HANDLE`, origin `dm` |
| `sql_statistics_null_handle` | `SQL_INVALID_HANDLE`, origin `dm` |

## Replay plan

- **`DriverApi` surface.** Add a `statistics(statement, catalog, schema,
  table, unique, reserved)` method named after the entrypoint
  (`SQLStatistics` → `statistics`), with each name represented by the existing
  `FilterArg` decoding so a null pointer, a NUL-terminated buffer, and an
  explicit length can be passed, and `unique`/`reserved` decoded from the
  recorded symbols.
- **Call decoding.** The handle is `"stmt"`/`"null"`; a null handle goes to the
  driver and returns `SQL_INVALID_HANDLE`. The three filters decode from
  `catalog`/`schema`/`table` (with the recorded `*Text`/`*Length`);
  `unique` is `SQL_INDEX_UNIQUE`/`SQL_INDEX_ALL` and `reserved` is
  `SQL_QUICK`/`SQL_ENSURE`. No result summary is needed: the fixture matches
  only `return`/`sql_state`; the recorded `result` is reference-only. Later
  metadata/fetch steps read the cursor through the existing methods.
- **Registry.** `"SQLStatistics"` is added to `KNOWN_CALLS` in
  `test-harness/src/function_baseline_replay.rs` and is deliberately **not** in
  `SUPPORTED_CALLS` in the fixture commit. When the entrypoint lands, add it to
  `SUPPORTED_CALLS` with an `execute_step` arm.
- **`PENDING_REPLAY`.** No explicit entries are added. The 16 flex/portable
  scenarios are auto-pending on the missing replay mapping (the
  `classify_scenario` reason: `SQLStatistics` has no replay mapping yet); the
  five `dm` scenarios never replay. The harness tests stay green.
- **Golden list.** When the mapping lands and the 16 scenarios go green, add
  them to `replayable_scenarios_are_the_expected_set` in
  `test-harness/src/function_baseline_replay.rs` in the same commit; that test
  deliberately fails until the new replayable set is acknowledged.
- **Assertions.** `step_matches`; `match` is `["return"]` for every successful
  call and `["return", "sql_state"]` for the `HY009`, `HY090`, `24000`, and
  `HY010` errors and for the `SQL_INVALID_HANDLE` after-disconnect step. No
  `result` field is matched.
- **Value policy.** The fixture never pins a row value, index name,
  cardinality, page count, or `TYPE` code. The mock and CSV samples expose the
  sample catalog rows and pin their values in their own test layers.

Per-scenario replay outcome:

| Scenario | Now | After `SQLStatistics` lands |
|---|---|---|
| `sql_statistics_table` | pending (no mapping) | green |
| `sql_statistics_table_orders` | pending | green |
| `sql_statistics_unique_only` | pending | green |
| `sql_statistics_reserved_ensure` | pending | green |
| `sql_statistics_table_percent_literal` | pending | green (successful empty result) |
| `sql_statistics_table_underscore_literal` | pending | green (successful empty result) |
| `sql_statistics_schema` | pending | green |
| `sql_statistics_schema_no_match` | pending | green (successful empty result) |
| `sql_statistics_catalog` | pending | green |
| `sql_statistics_catalog_no_match` | pending | green (successful empty result) |
| `sql_statistics_no_match` | pending | green (successful empty result) |
| `sql_statistics_open_cursor` | pending | green (`SQL_ERROR`/`24000`) |
| `sql_statistics_after_prepare` | pending | green (`SQLExecute` `HY010`) |
| `sql_statistics_then_metadata` | pending | green (metadata reads the catalog IRD) |
| `sql_statistics_then_fetch` | pending | green (fetch/get-data read the catalog page) |
| `sql_statistics_after_disconnect` | pending | green (`SQL_INVALID_HANDLE`) |
| `sql_statistics_all` | never replays (dm) | never replays; host-only test pins `HY009` |
| `sql_statistics_null_vs_empty` | never replays (dm) | never replays; host-only test pins `HY009` then the empty result |
| `sql_statistics_negative_length` | never replays (dm) | never replays; host-only test pins `HY090` |
| `sql_statistics_stale_handle` | never replays (dm) | never replays; host-only test pins `SQL_INVALID_HANDLE` |
| `sql_statistics_null_handle` | never replays (dm) | never replays; host-only test pins `SQL_INVALID_HANDLE` |

## Conflicts / pending

- **No reference/capture conflict.** The required-`TableName` `HY009`, the
  literal-name behavior, the open-cursor `24000`, and the prepared-state
  clearing all agree between the reference and the capture.
- **`HY009`/`HY090` are DM-produced but the tool records `origin` as
  `driver`.** The messages are `[Microsoft][ODBC Driver Manager] ...` and the
  reference annotates both (DM); the origin heuristic labels any diagnostic
  attached to a valid statement handle as `driver`. The scenarios are
  classified `portability = "dm"` (the `SQLPrimaryKeys`/`SQLForeignKeys`
  precedent), so the recorded `origin` label does not change replay policy.
- **SQL Server returns wide character columns.** `TABLE_CAT`, `TABLE_SCHEM`,
  `TABLE_NAME`, `INDEX_QUALIFIER`, `INDEX_NAME`, and `COLUMN_NAME` are
  `SQL_WVARCHAR` where the reference says `varchar`. This is a permitted
  driver-defined metadata choice, not a capture/reference conflict.
- **The table statistic is returned for `SQL_INDEX_UNIQUE`.** The reference
  says `Unique` selects the index type and the result set combines the table
  statistic with index rows; the capture returns the `TYPE` 0 table-stat row
  for both `Unique` values. This is consistent with the reference and is
  recorded, not matched.
- **Captured rows are not portable.** SQL Server returns its own catalog
  (`flex_odbc_test`), schema (`dbo`), index names (`PK_customers`,
  `PK_orders`), cardinalities, and page counts. The helper keeps only the
  sample catalog's rows; none of it is matched.
- **Pending replay dependency.** The 16 flex/portable scenarios stay
  auto-pending until the host entrypoint, replay mapping, mock, and sample
  backends land. No explicit `PENDING_REPLAY` entry and no `docs/archive/deferred.md`
  entry are added for them (the `SQLPrimaryKeys`/`SQLForeignKeys` fixture
  precedent).
