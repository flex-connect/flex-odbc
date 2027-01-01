# SQLPrimaryKeys (Phase 4)

## Reference

- [SQLPrimaryKeys function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlprimarykeys-function?view=sql-server-ver17)
  — syntax, the three filters (`CatalogName`/`NameLength1`, `SchemaName`/
  `NameLength2`, `TableName`/`NameLength3`), return codes, diagnostics, the
  six-column result set, and the `TABLE_CAT`/`TABLE_SCHEM`/`TABLE_NAME`/
  `KEY_SEQ` ordering rule.
- [Arguments in Catalog Functions](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/arguments-in-catalog-functions?view=sql-server-ver17)
  — `SQL_ATTR_METADATA_ID` `SQL_FALSE` (the default) makes these ordinary
  argument values; `SQL_TRUE` makes all three identifier arguments.
- [Pattern Value Arguments](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/pattern-value-arguments?view=sql-server-ver17)
  — general catalog pattern rules; `SQLPrimaryKeys` is different: all three
  names cannot contain a string search pattern.
- `um/sql.h` and `um/sqlext.h` (Windows SDK 10.0.26100.0) — `SQL_NTS` (-3) and
  the ANSI entrypoint signature.

ANSI `SQLPrimaryKeys` only. `SQLPrimaryKeysW` is a **separate later Phase 5
PR** (it is on the remaining W-list) and is out of scope for this slice.

## Reference digest

Verbatim from the page above. Do not paraphrase.

### Syntax

```cpp
SQLRETURN SQLPrimaryKeys(
     SQLHSTMT       StatementHandle,
     SQLCHAR *      CatalogName,
     SQLSMALLINT    NameLength1,
     SQLCHAR *      SchemaName,
     SQLSMALLINT    NameLength2,
     SQLCHAR *      TableName,
     SQLSMALLINT    NameLength3);
```

### Arguments

*StatementHandle* [Input] Statement handle.

*CatalogName* [Input] Catalog name. If a driver supports catalogs for some
tables but not for others, such as when the driver retrieves data from
different DBMSs, an empty string ("") denotes those tables that do not have
catalogs. *CatalogName* cannot contain a string search pattern.

If the SQL_ATTR_METADATA_ID statement attribute is set to SQL_TRUE,
*CatalogName* is treated as an identifier and its case is not significant. If
it is SQL_FALSE, *CatalogName* is an ordinary argument; it is treated
literally, and its case is significant. For more information, see [Arguments
in Catalog Functions](../develop-app/arguments-in-catalog-functions).

*NameLength1* [Input] Length in characters of \**CatalogName*.

*SchemaName* [Input] Schema name. If a driver supports schemas for some tables
but not for others, such as when the driver retrieves data from different
DBMSs, an empty string ("") denotes those tables that do not have schemas.
*SchemaName* cannot contain a string search pattern.

If the SQL_ATTR_METADATA_ID statement attribute is set to SQL_TRUE,
*SchemaName* is treated as an identifier and its case is not significant. If
it is SQL_FALSE, *SchemaName* is an ordinary argument; it is treated
literally, and its case is not significant.

*NameLength2* [Input] Length in characters of \**SchemaName*.

*TableName* [Input] Table name. This argument cannot be a null pointer.
*TableName* cannot contain a string search pattern.

If the SQL_ATTR_METADATA_ID statement attribute is set to SQL_TRUE,
*TableName* is treated as an identifier and its case is not significant. If it
is SQL_FALSE, *TableName* is an ordinary argument; it is treated literally,
and its case is not significant.

*NameLength3* [Input] Length in characters of \**TableName*.

### Returns

SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_STILL_EXECUTING, SQL_ERROR, or
SQL_INVALID_HANDLE.

### SQLSTATE

When **SQLPrimaryKeys** returns SQL_ERROR or SQL_SUCCESS_WITH_INFO, an
associated SQLSTATE value can be obtained by calling **SQLGetDiagRec** with a
*HandleType* of SQL_HANDLE_STMT and a *Handle* of *StatementHandle*. The
following table lists the SQLSTATE values commonly returned by
**SQLPrimaryKeys** and explains each one in the context of this function; the
notation "(DM)" precedes the descriptions of SQLSTATEs returned by the Driver
Manager. The return code associated with each SQLSTATE value is SQL_ERROR,
unless noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| 24000 | Invalid cursor state | (DM) A cursor was open on the *StatementHandle*, and **SQLFetch** or **SQLFetchScroll** had been called. A cursor was open on the *StatementHandle*, but **SQLFetch** or **SQLFetchScroll** had not been called. |
| 40001 | Serialization failure | The transaction was rolled back due to a resource deadlock with another transaction. |
| 40003 | Statement completion unknown | The associated connection failed during the execution of this function, and the state of the transaction cannot be determined. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
| HY008 | Operation canceled | Asynchronous processing was enabled for the *StatementHandle*. The function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle*. Then the function was called again on the *StatementHandle*. The function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle* from a different thread in a multithread application. |
| HY009 | Invalid use of null pointer | (DM) The *TableName* argument was a null pointer. The SQL_ATTR_METADATA_ID statement attribute was set to SQL_TRUE, the *CatalogName* argument was a null pointer, and **SQLGetInfo** with the SQL_CATALOG_NAME information type returns that catalog names are supported. (DM) The SQL_ATTR_METADATA_ID statement attribute was set to SQL_TRUE, and the *SchemaName* argument was a null pointer. |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. This asynchronous function was still executing when the **SQLPrimaryKeys** function was called. (DM) **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** was called for the *StatementHandle* and returned SQL_PARAM_DATA_AVAILABLE. This function was called before data was retrieved for all streamed parameters. (DM) An asynchronously executing function (not this one) was called for the *StatementHandle* and was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for the *StatementHandle* and returned SQL_NEED_DATA. This function was called before data was sent for all data-at-execution parameters or columns. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY090 | Invalid string or buffer length | (DM) The value of one of the name length arguments was less than 0 but not equal to SQL_NTS, and the associated name argument is not a null pointer. The value of one of the name length arguments exceeded the maximum length value for the corresponding name. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see [SQLEndTran Function](sqlendtran-function). |
| HYC00 | Optional feature not implemented | A catalog was specified, and the driver or data source does not support catalogs. A schema was specified and the driver or data source does not support schemas. The combination of the current settings of the SQL_ATTR_CONCURRENCY and SQL_ATTR_CURSOR_TYPE statement attributes was not supported by the driver or data source. The SQL_ATTR_USE_BOOKMARKS statement attribute was set to SQL_UB_VARIABLE, and the SQL_ATTR_CURSOR_TYPE statement attribute was set to a cursor type for which the driver does not support bookmarks. |
| HYT00 | Timeout expired | The timeout period expired before the data source returned the requested result set. The timeout period is set through **SQLSetStmtAttr**, SQL_ATTR_QUERY_TIMEOUT. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL_ATTR_CONNECTION_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver associated with the *StatementHandle* does not support the function. |
| IM017 | Polling is disabled in asynchronous notification mode | Whenever the notification model is used, polling is disabled. |
| IM018 | **SQLCompleteAsync** has not been called to complete the previous asynchronous operation on this handle. | If the previous function call on the handle returns SQL_STILL_EXECUTING and if notification mode is enabled, **SQLCompleteAsync** must be called on the handle to do post-processing and complete the operation. |

### Comments (result set)

**SQLPrimaryKeys** returns the results as a standard result set, ordered by
TABLE_CAT, TABLE_SCHEM, TABLE_NAME, and KEY_SEQ. For information about how
this information might be used, see [Uses of Catalog
Data](../develop-app/uses-of-catalog-data).

The following columns have been renamed for ODBC 3.*x*. The column name
changes do not affect backward compatibility because applications bind by
column number.

| ODBC 2.0 column | ODBC 3.*x*column |
| --- | --- |
| TABLE_QUALIFIER | TABLE_CAT |
| TABLE_OWNER | TABLE_SCHEM |

To determine the actual lengths of the TABLE_CAT, TABLE_SCHEM, TABLE_NAME,
and COLUMN_NAME columns, call **SQLGetInfo** with the
SQL_MAX_CATALOG_NAME_LEN, SQL_MAX_SCHEMA_NAME_LEN, SQL_MAX_TABLE_NAME_LEN,
and SQL_MAX_COLUMN_NAME_LEN options.

The following table lists the columns in the result set. Additional columns
beyond column 6 (PK_NAME) can be defined by the driver. An application should
gain access to driver-specific columns by counting down from the end of the
result set rather than specifying an explicit ordinal position.

| Column name | Column number | Data type | Comments |
| --- | --- | --- | --- |
| TABLE_CAT (ODBC 1.0) | 1 | Varchar | Primary key table catalog name; NULL if not applicable to the data source. If a driver supports catalogs for some tables but not for others, such as when the driver retrieves data from different DBMSs, it returns an empty string ("") for those tables that do not have catalogs. |
| TABLE_SCHEM (ODBC 1.0) | 2 | Varchar | Primary key table schema name; NULL if not applicable to the data source. If a driver supports schemas for some tables but not for others, such as when the driver retrieves data from different DBMSs, it returns an empty string ("") for those tables that do not have schemas. |
| TABLE_NAME (ODBC 1.0) | 3 | Varchar not NULL | Primary key table name. |
| COLUMN_NAME (ODBC 1.0) | 4 | Varchar not NULL | Primary key column name. The driver returns an empty string for a column that does not have a name. |
| KEY_SEQ (ODBC 1.0) | 5 | Smallint not NULL | Column sequence number in key (starting with 1). |
| PK_NAME (ODBC 2.0) | 6 | Varchar | Primary key name. NULL if not applicable to the data source. |

## Scope of this slice

`SQLPrimaryKeys` is **sidecar-backed**, like `SQLTables`/`SQLColumns`: the
backend owns the primary-key catalog, the host forwards the three names, and
the backend returns the rows. The SQL Server capture is the oracle only for the
call's **shape**: return codes, `SQLSTATE`s, filter behavior, sequence rules,
and the result-set columns. The captured row values (the SQL Server schema,
its catalog `flex_odbc_test`, and the names `PK_customers`/`PK_orders`) are
**backend-specific and reference-only**; no scenario matches `result`.

### Result-set columns (reference)

Six columns, in this order: `TABLE_CAT`, `TABLE_SCHEM`, `TABLE_NAME`,
`COLUMN_NAME`, `KEY_SEQ`, `PK_NAME`. Rows are ordered by `TABLE_CAT`,
`TABLE_SCHEM`, `TABLE_NAME`, and `KEY_SEQ`. A driver may define additional
columns beyond column 6. The capture returns exactly the six reference
columns; the character columns are `SQL_WVARCHAR` where the reference says
`Varchar` (same character family; see "Conflicts / pending").

### Filter semantics (reference-derived)

- `CatalogName`, `SchemaName`, and `TableName` are **literal value arguments**,
  not search patterns. `%` and `_` are matched literally.
- A **null pointer** for `CatalogName`/`SchemaName` does not constrain the
  search. A null `TableName` is invalid: `SQL_ERROR`/`HY009` (DM).
- A **valid pointer to a zero-length string** for `CatalogName`/`SchemaName`
  denotes tables that have no catalog/schema; for `TableName` it matches only
  the empty table name and normally returns no rows.
- `SQL_ATTR_METADATA_ID` is implemented at statement and connection scope
  (phase 5; `docs/test-specs/phase-5/sql-attributes.md`). The baseline never
  sets it, so the captured scenarios run with the effective `SQL_FALSE` default
  above. Under effective `SQL_TRUE` (statement setting, else connection
  setting, else `SQL_FALSE`), `CatalogName`, `SchemaName`, and `TableName` are
  identifier arguments: a null pointer is `HY009` (`CatalogName` included
  because `SQL_CATALOG_NAME` returns `"Y"`; `TableName` is already `HY009`
  under either mode), nondelimited text is folded to uppercase with
  case-insensitive matching and trailing spaces removed, a `"`-delimited
  string is literal between the delimiters, and `%`/`_` are literal. The
  identifier scenarios are the phase-5 catalog table
  (`primary_keys_metadata_id_true_*`) — no new capture.

### Implementation approach (the coder's contract)

- **Wire request.** Add a `get_primary_keys` request carrying `connection_id`,
  `statement_id`, `catalog` and `schema` as **optional strings**, `table` as a
  **required string** (the reference forbids a null `TableName`), and
  `max_rows = PAGE_SIZE` (500). Proto3 field presence distinguishes a null
  `catalog`/`schema` from a zero-length string. The envelope request entry is
  `get_primary_keys = 27` (the request body uses 10–26 and 30; 27 is free).
  The backend answers with the existing `OperationResponse` `Result`/`Page`
  shape (six columns; rows ordered by `TABLE_CAT`, `TABLE_SCHEM`,
  `TABLE_NAME`, `KEY_SEQ`).
- **Follow-up pages.** Reuse the existing `fetch` request, keyed by
  `(connection_id, statement_id)`, as a query or `SQLTables` page is fetched.
- **Host.** Validate the statement handle and connection state, reject a null
  `TableName` with `HY009` and a negative name length (other than `SQL_NTS`)
  with `HY090`, forward the three filters verbatim (no host-side matching),
  install the returned `Result`/`Page` on the statement and open a cursor, and
  **clear any prepared state**. Under `SQL_ATTR_METADATA_ID = SQL_TRUE` the
  null-`CatalogName`/`SchemaName` `HY009` check is the sidecar's (forwarded
  attribute policy; the host does not pre-check forwarded values, ADR 0012),
  while the required `TableName` check stays host-side because it applies in
  both modes.
- **Errors.** A transport failure is `08S01` with the sidecar shut down. An
  already-open cursor is `SQL_ERROR`/`24000` and the open cursor is not
  replaced or closed. A stale/disconnected statement is
  `SQL_INVALID_HANDLE`.
- **Sample rows.** The mock sidecar and the CSV samples expose one primary-key
  row each for `customers.customer_id` and `orders.order_id`, with `KEY_SEQ`
  1 and their own `PK_NAME`. Their own test layers pin those values; this
  fixture never matches them.

### Capture helper

`tools/sqlserver-baseline/Scenarios/PrimaryKeysScenarios.cs`
(`Scenarios.PrimaryKeys`) is appended to `Catalog.All` after
`Scenarios.Columns`, keeping the checked-in JSON insertion-only.
`ScenarioContext.GetPrimaryKeys` records each filter's kind in the step args:

- `catalog`/`schema`/`table`: `"null"`, `"nts"`, or `"explicit"`.
- `<name>Text`: the ANSI text for the non-null kinds (an empty string is
  recorded as `""`, distinct from a null pointer).
- `<name>Length`: the character count for the `"explicit"` kind only.

On success the helper reads the result set with
`SQLNumResultCols`/`SQLDescribeCol`/`SQLFetch`/`SQLGetData` in the `Run`
customize hook, outside the recorded steps. It stores `columnCount`, the
returned column definitions, the total `rowCount`, and the rows for the sample
catalog's `customers`/`orders` with the six reference fields (`tableCat`,
`tableSchem`, `tableName`, `columnName`, `keySeq`, `pkName`). Those values are
reference-only and never matched. Scenarios that exercise the cursor pass
`readResult: false`.

## Scenarios

All scenarios live in `tools/sqlserver-baseline/Scenarios/PrimaryKeysScenarios.cs`
(`Scenarios.PrimaryKeys`).

- `sql_primary_keys_all` — all three filters null: the reference's required
  `TableName` (`HY009`).
- `sql_primary_keys_table` — `TableName` `"customers"` (`SQL_NTS`), others null:
  the one primary-key column.
- `sql_primary_keys_table_orders` — `TableName` `"orders"`: the second sample
  table's primary key, confirming `KEY_SEQ` and `PK_NAME` from the capture.
- `sql_primary_keys_table_wildcard` — `TableName` `"c%"`: literal, not a search
  pattern, so a successful empty result.
- `sql_primary_keys_schema` — `SchemaName` `"dbo"` plus `TableName`
  `"customers"`: schema match.
- `sql_primary_keys_schema_no_match` — `SchemaName` `"no_such_schema_xyz"`: a
  successful, empty result set.
- `sql_primary_keys_catalog` — `CatalogName` `"flex_odbc_test"` plus
  `TableName` `"customers"`: catalog match.
- `sql_primary_keys_catalog_no_match` — `CatalogName` `"no_such_catalog_xyz"`:
  a successful, empty result set.
- `sql_primary_keys_no_match` — `TableName` `"no_such_table_xyz"`: a
  successful, empty result set.
- `sql_primary_keys_null_vs_empty` — null `TableName` (`HY009`), then
  `TableName` `""` (successful empty result): the required-argument contrast.
- `sql_primary_keys_negative_length` — `TableName` `"customers"` with an
  explicit `NameLength3` of `-5`: `HY090`.
- `sql_primary_keys_open_cursor` — `SQLExecDirect` a SELECT (cursor open, no
  fetch), then call with a valid table: `24000`.
- `sql_primary_keys_after_prepare` — prepare a SELECT, call, `SQLCloseCursor`,
  `SQLExecute`: shows the prepared state was cleared (`HY010`).
- `sql_primary_keys_then_metadata` — call (cursor left untouched), then
  `SQLNumResultCols` and `SQLDescribeCol` on the six reference columns.
- `sql_primary_keys_then_fetch` — call (cursor left untouched), then
  `SQLFetch` and `SQLGetData` for column 1.
- `sql_primary_keys_null_handle` — `SQLPrimaryKeys(NULL, ...)`: DM-screened.

There is deliberately **no before-connect scenario**: a statement handle cannot
exist on an allocated-but-unconnected connection (`SQLAllocHandle(STMT)` is
`08003`). There is also no after-disconnect scenario: `SQLDisconnect`
invalidates the connection's statements uniformly (D1).

## Expected outcomes

Captured from the SQL Server ODBC driver through the Windows Driver Manager.
`Match` is the fixture's matcher policy; `result` is never matched.

| Scenario | Call | Return | SQLSTATE | Match | Classification |
|---|---|---|---|---|---|
| `sql_primary_keys_all` | `SQLPrimaryKeys` (all null) | `SQL_ERROR` | `HY009` | return, sql_state | flex / dm |
| `sql_primary_keys_table` | `SQLPrimaryKeys` (`customers`) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_primary_keys_table_orders` | `SQLPrimaryKeys` (`orders`) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_primary_keys_table_wildcard` | `SQLPrimaryKeys` (`c%`) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_primary_keys_schema` | `SQLPrimaryKeys` (`dbo`, `customers`) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_primary_keys_schema_no_match` | `SQLPrimaryKeys` (bad schema) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_primary_keys_catalog` | `SQLPrimaryKeys` (`flex_odbc_test`, `customers`) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_primary_keys_catalog_no_match` | `SQLPrimaryKeys` (bad catalog) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_primary_keys_no_match` | `SQLPrimaryKeys` (bad table) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_primary_keys_null_vs_empty` | `SQLPrimaryKeys` (null table) | `SQL_ERROR` | `HY009` | return, sql_state | flex / dm |
| | `SQLPrimaryKeys` (`""` table) | `SQL_SUCCESS` | — | return | |
| `sql_primary_keys_negative_length` | `SQLPrimaryKeys` (`NameLength3` -5) | `SQL_ERROR` | `HY090` | return, sql_state | flex / dm |
| `sql_primary_keys_open_cursor` | `SQLExecDirect` | `SQL_SUCCESS` | — | return | flex / portable |
| | `SQLPrimaryKeys` | `SQL_ERROR` | `24000` | return, sql_state | |
| `sql_primary_keys_after_prepare` | `SQLPrepare` | `SQL_SUCCESS` | — | return | flex / portable |
| | `SQLPrimaryKeys` | `SQL_SUCCESS` | — | return | |
| | `SQLCloseCursor` | `SQL_SUCCESS` | — | return | |
| | `SQLExecute` | `SQL_ERROR` | `HY010` | return, sql_state | |
| `sql_primary_keys_then_metadata` | `SQLPrimaryKeys` | `SQL_SUCCESS` | — | return | flex / portable |
| | `SQLNumResultCols` | `SQL_SUCCESS` | — | return | |
| | `SQLDescribeCol` 1–6 | `SQL_SUCCESS` | — | return | |
| `sql_primary_keys_then_fetch` | `SQLPrimaryKeys` | `SQL_SUCCESS` | — | return | flex / portable |
| | `SQLFetch` | `SQL_SUCCESS` | — | return | |
| | `SQLGetData` col 1 | `SQL_SUCCESS` | — | return | |
| `sql_primary_keys_null_handle` | `SQLPrimaryKeys(NULL, ...)` | `SQL_INVALID_HANDLE` | — | return | flex / dm |

Captured values recorded for reference only (never matched):

| Scenario | Captured result |
|---|---|
| `sql_primary_keys_table` | 6 columns; 1 row: `flex_odbc_test` / `dbo` / `customers` / `customer_id` / `KEY_SEQ` 1 / `PK_customers` |
| `sql_primary_keys_table_orders` | 6 columns; 1 row: `flex_odbc_test` / `dbo` / `orders` / `order_id` / `KEY_SEQ` 1 / `PK_orders` |
| `sql_primary_keys_table_wildcard` | 6 columns; 0 rows (literal `c%`) |
| `sql_primary_keys_schema` | 6 columns; 1 row (`customers.customer_id`) |
| `sql_primary_keys_schema_no_match` | 6 columns; 0 rows |
| `sql_primary_keys_catalog` | 6 columns; 1 row (`customers.customer_id`) |
| `sql_primary_keys_catalog_no_match` | 6 columns; 0 rows |
| `sql_primary_keys_no_match` | 6 columns; 0 rows |
| `sql_primary_keys_null_vs_empty` | null `TableName`: `[Microsoft][ODBC Driver Manager] Invalid use of null pointer`; `""`: 0 rows |
| `sql_primary_keys_negative_length` | `[Microsoft][ODBC Driver Manager] Invalid string or buffer length` |
| `sql_primary_keys_open_cursor` | `[Microsoft][ODBC SQL Server Driver]Invalid cursor state` |
| `sql_primary_keys_after_prepare` | `SQLExecute` `HY010` (message not matched) |
| `sql_primary_keys_then_metadata` | `SQLNumResultCols` 6; `SQLDescribeCol` 1–6 all `SQL_SUCCESS` |
| `sql_primary_keys_then_fetch` | first row column 1 is `flex_odbc_test` |
| `sql_primary_keys_null_handle` | `SQL_INVALID_HANDLE`, origin `dm` |

## Resolved decisions

- **Null vs empty.** `CatalogName`/`SchemaName`: null means unconstrained; `""`
  means tables with no catalog/schema. `TableName` is required, so null is
  `HY009` (captured) while `""` is a literal empty name (successful, no rows).
  The `get_primary_keys` request models this with optional `catalog`/`schema`
  and a required `table`.
- **Negative length.** A negative `NameLength` other than `SQL_NTS` with a
  non-null name is `HY090` (reference DM; capture message from the Driver
  Manager). The scenario is classified `dm`.
- **Open-cursor order.** The `24000` gate is checked with a valid table, so it
  is not masked by the required-`TableName` check; the capture shows
  `SQL_ERROR`/`24000` and the open cursor is not replaced.
- **Prepared state.** A successful catalog call replaces the statement's query
  state; `SQLExecute` afterwards is `SQL_ERROR`/`HY010`.
- **Invalid handles.** A null handle is `SQL_INVALID_HANDLE` (DM-screened).
  Stale handles and disconnected connections are `SQL_INVALID_HANDLE`
  uniformly (D1), not separately captured.
- **Six result columns and their source.** The backend supplies `TABLE_CAT`,
  `TABLE_SCHEM`, `TABLE_NAME`, `COLUMN_NAME`, `KEY_SEQ`, and `PK_NAME` in the
  reply's `Result`; the host installs that shape and does not synthesize
  values. The SQL Server capture returns exactly these six; the character
  columns are `SQL_WVARCHAR`, `KEY_SEQ` is `SQL_SMALLINT`.

## Replay plan

- **`DriverApi` surface.** Add a `primary_keys(statement, catalog, schema,
  table)` method named after the entrypoint (`SQLPrimaryKeys` → `primary_keys`),
  each filter represented so a null pointer, a NUL-terminated buffer, and an
  explicit length can be passed. Reuse the existing `FilterArg` decoding that
  `SQLTables`/`SQLColumns` use.
- **Call decoding.** The handle is `"stmt"`/`"null"`; a null handle goes to the
  driver and returns `SQL_INVALID_HANDLE`. No result summary is needed: the
  fixture matches only `return`/`sql_state`; the recorded `result` is
  reference-only. Later metadata/fetch steps read the cursor through the
  existing methods.
- **Registry.** `"SQLPrimaryKeys"` is added to `KNOWN_CALLS` in
  `test-harness/src/function_baseline_replay.rs` and is deliberately **not** in
  `SUPPORTED_CALLS` in the fixture commit. When the entrypoint lands, add it to
  `SUPPORTED_CALLS` with an `execute_step` arm.
- **`PENDING_REPLAY`.** No explicit entries are added. The twelve flex/portable
  scenarios are auto-pending on the missing replay mapping (the
  `classify_scenario` reason: `SQLPrimaryKeys` has no replay mapping yet); the
  four `dm` scenarios never replay. The harness tests stay green.
- **Golden list.** When the mapping lands and the twelve scenarios go green,
  add them to `replayable_scenarios_are_the_expected_set` in
  `test-harness/src/function_baseline_replay.rs` in the same commit; that test
  deliberately fails until the new replayable set is acknowledged.
- **Assertions.** `step_matches`; `match` is `["return"]` for every successful
  call and `["return", "sql_state"]` for the `HY009`, `HY090`, `24000`, and
  `HY010` errors. No `result` field is matched.
- **Value policy.** The fixture never pins a row value, `KEY_SEQ`, or
  `PK_NAME`. The mock and CSV samples expose the two primary keys and pin
  their rows in their own test layers.

Per-scenario replay outcome:

| Scenario | Now | After `SQLPrimaryKeys` lands |
|---|---|---|
| `sql_primary_keys_table` | pending (no mapping) | green (`SQL_SUCCESS`) |
| `sql_primary_keys_table_orders` | pending | green |
| `sql_primary_keys_table_wildcard` | pending | green (successful empty result) |
| `sql_primary_keys_schema` | pending | green |
| `sql_primary_keys_schema_no_match` | pending | green |
| `sql_primary_keys_catalog` | pending | green |
| `sql_primary_keys_catalog_no_match` | pending | green |
| `sql_primary_keys_no_match` | pending | green (successful empty result) |
| `sql_primary_keys_open_cursor` | pending | green (`SQL_ERROR`/`24000`) |
| `sql_primary_keys_after_prepare` | pending | green (`SQLExecute` `HY010`) |
| `sql_primary_keys_then_metadata` | pending | green (metadata reads the catalog IRD) |
| `sql_primary_keys_then_fetch` | pending | green (fetch/get-data read the catalog page) |
| `sql_primary_keys_all` | never replays (dm) | never replays; host-only test pins `HY009` |
| `sql_primary_keys_null_vs_empty` | never replays (dm) | never replays; host-only test pins `HY009` then the empty result |
| `sql_primary_keys_negative_length` | never replays (dm) | never replays; host-only test pins `HY090` |
| `sql_primary_keys_null_handle` | never replays (dm) | never replays; host-only test pins `SQL_INVALID_HANDLE` |

## Shared-file updates (coder)

Numbers recomputed from the tree on this branch; do not copy them from the
brief.

- **Proto.** `proto/statement.proto`: add `GetPrimaryKeysRequest` after
  `GetColumnsRequest` with `connection_id`, `statement_id`, optional `catalog`,
  optional `schema`, required `string table`, and `max_rows`. `proto/driver.proto`:
  `GetPrimaryKeysRequest get_primary_keys = 27;` in the request `oneof body`
  (10–26 and 30 are taken). The reply reuses `OperationResponse`.
- **Host.** Add the ANSI `SQLPrimaryKeys` export in `sdk/src/odbc/ffi/` and the
  owning-object method (ADR 0003), mirroring `SQLColumns`: validate the handle
  and connection, run the `24000` open-cursor gate, reject a null `TableName`
  with `HY009` and a negative length other than `SQL_NTS` with `HY090`, then
  `begin_catalog_call`/forward the three filters, `install_catalog_result` from
  the reply's `Result`/`Page`, and clear prepared state.
- **Mock and samples.** `test-harness/src/bin/mock_sidecar.rs`: handle the
  `get_primary_keys` request and add `filtered_primary_keys`. Implement the same
  request in the Rust, C#, and Java CSV backends (their routers and
  `ISidecarBackend`/`Backend`/`StatementHandler` equivalents), returning the
  `customers.customer_id` and `orders.order_id` primary-key rows.
- **Functions table.** `sdk/src/odbc/functions.rs`: set
  `SQL_API_SQLPRIMARYKEYS = 65` to `true`, and add it to the
  `exported_entrypoints_are_supported` test list.
- **Exports.** `sdk/abi-tests/exported-symbols.txt`: add `"SQLPrimaryKeys"`
  (no W form in this slice). The ABI test
  (`sdk/abi-tests/tests/export_table.rs`) and `scripts/test.ps1` compare the
  actual DLL export table against this shared list in both directions; there is
  no `EXPORTED` array or script export array to grow.
- **Supported-function counts.** `test-harness/tests/connection_get_functions.rs`:
  the comment becomes "55 exported symbols over 39 supported ids" and the
  `set_bits` assertion goes 40 → 41 (39 driver ids + the two Driver Manager
  functions).
- **Rules and docs that carry the count / remaining list.**
  `.claude/rules/odbc-behavior.md`: the `SQLGetFunctions` bullet (38 supported
  ids / 54 exported symbols → 39 / 55) and the `SQLTables` bullet ("Only
  `SQLPrimaryKeys`/`SQLForeignKeys` remain" → "Only `SQLForeignKeys`
  remains"). `docs/archive/roadmap.md`: the Phase 4 row (five catalog/info functions →
  six; `SQLPrimaryKeys` lands, `SQLForeignKeys` remains) and the Phase 5
  remaining W-list already names `SQLPrimaryKeysW`.
  `docs/handoff.md`: remove `SQLPrimaryKeys` from the "Not implemented" list and
  adjust the replay-count sentence.
- **Wide form.** `SQLPrimaryKeysW` is a **separate later PR** (remaining
  W-list), not part of this ANSI slice. Do not add its export or
  `SQLGetFunctions` id here.

## Conflicts / pending

- **The brief described "all filters null" as the unfiltered list.** The
  reference says `TableName` cannot be a null pointer (`HY009`, DM) and the
  capture confirms `SQL_ERROR`/`HY009` with the Driver Manager message. Both
  agree, so this is not a reference/capture conflict; `sql_primary_keys_all`
  captures the required-argument behavior, and `sql_primary_keys_table` is the
  success path. Classification is `flex/dm`, not `flex/portable`.
- **`HY009`/`HY090` are DM-produced but the tool records `origin` as
  `driver`.** The messages are `[Microsoft][ODBC Driver Manager] ...` and the
  reference annotates both (DM); the origin heuristic labels any diagnostic
  attached to a valid statement handle as `driver`. The scenarios are
  classified `portability = "dm"` (consistent with `bind_col_negative_buffer_length`
  and `prepare_negative_length`), so the recorded `origin` label does not
  change replay policy.
- **SQL Server returns wide character columns.** `TABLE_CAT`, `TABLE_SCHEM`,
  `TABLE_NAME`, `COLUMN_NAME`, and `PK_NAME` are `SQL_WVARCHAR` where the
  reference says `Varchar`. This is the same character family and the reference
  permits driver-defined metadata; it is not a capture/reference conflict.
- **Captured rows are not portable.** SQL Server returns its own catalog
  (`flex_odbc_test`), schema (`dbo`), and `PK_NAME`s (`PK_customers`,
  `PK_orders`). The helper keeps only the sample catalog's rows; none of it is
  matched.
- **`TableName` is literal, not a pattern.** `"c%"` matches no table and
  returns a successful empty result. This differs from `SQLTables`/
  `SQLColumns` and is pinned by `sql_primary_keys_table_wildcard`.
- **Pending replay dependency.** The twelve flex/portable scenarios stay
  auto-pending until the host entrypoint, replay mapping, mock, and sample
  backends land. No explicit `PENDING_REPLAY` entry and no `docs/archive/deferred.md`
  entry are added for them (matching the `SQLColumns` fixture precedent).
