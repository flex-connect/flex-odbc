# SQLProcedures (Phase 5)

## Reference

- [SQLProcedures function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlprocedures-function?view=sql-server-ver17)
  — syntax, the three arguments and their lengths, the `HY009`/`HY090`
  argument rules, the search-pattern rules, and the eight-column result set.
- [Arguments in Catalog Functions](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/arguments-in-catalog-functions?view=sql-server-ver17)
  — `SQL_ATTR_METADATA_ID` `SQL_FALSE` (the default) makes `CatalogName` an
  ordinary literal argument and `SchemaName`/`ProcName` pattern value
  arguments; `SQL_TRUE` makes all three identifiers.
- `um/sql.h` and `um/sqlext.h` (Windows SDK 10.0.26100.0) — `SQL_NTS` (-3) and
  the ANSI entrypoint signature.

ANSI `SQLProcedures` only. `SQLProceduresW` is a **separate later Phase 5 PR**
(it is on the remaining W-list) and is out of scope for this slice; this
fixture adds no wide export. The ANSI form lands first, the same
`SQLForeignKeys`/`SQLStatistics` ANSI-before-wide precedent.

## Reference digest

Verbatim from the page above. Do not paraphrase.

### Syntax

```cpp
SQLRETURN SQLProcedures(  
     SQLHSTMT       StatementHandle,  
     SQLCHAR *      CatalogName,  
     SQLSMALLINT    NameLength1,  
     SQLCHAR *      SchemaName,  
     SQLSMALLINT    NameLength2,  
     SQLCHAR *      ProcName,  
     SQLSMALLINT    NameLength3);  
```

### Arguments

*StatementHandle* [Input] Statement handle.

*CatalogName* [Input] Procedure catalog. If a driver supports catalogs for some
tables but not for others, such as when the driver retrieves data from
different DBMSs, an empty string ("") denotes those tables that do not have
catalogs. *CatalogName* cannot contain a string search pattern.

If the SQL\_ATTR\_METADATA\_ID statement attribute is set to SQL\_TRUE,
*CatalogName* is treated as an identifier and its case is not significant. If
it is SQL\_FALSE, *CatalogName* is an ordinary argument; it is treated
literally, and its case is significant. For more information, see [Arguments in
Catalog Functions](../develop-app/arguments-in-catalog-functions).

*NameLength1* [Input] Length in characters of \**CatalogName*.

*SchemaName* [Input] String search pattern for procedure schema names. If a
driver supports schemas for some procedures but not for others, such as when
the driver retrieves data from different DBMSs, an empty string ("") denotes
those procedures that do not have schemas.

If the SQL\_ATTR\_METADATA\_ID statement attribute is set to SQL\_TRUE,
*SchemaName* is treated as an identifier and its case is not significant. If it
is SQL\_FALSE, *SchemaName* is a pattern value argument; it is treated
literally, and its case is significant.

*NameLength2* [Input] Length in characters of \**SchemaName*.

*ProcName* [Input] String search pattern for procedure names.

If the SQL\_ATTR\_METADATA\_ID statement attribute is set to SQL\_TRUE,
*ProcName* is treated as an identifier and its case is not significant. If it
is SQL\_FALSE, *ProcName* is a pattern value argument; it is treated literally,
and its case is significant.

*NameLength3* [Input] Length in characters of \**ProcName*.

### Returns

SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_STILL\_EXECUTING, SQL\_ERROR, or
SQL\_INVALID\_HANDLE.

### SQLSTATE (Diagnostics)

When **SQLProcedures** returns SQL\_ERROR or SQL\_SUCCESS\_WITH\_INFO, an
associated SQLSTATE value can be obtained by calling **SQLGetDiagRec** with a
*HandleType* of SQL\_HANDLE\_STMT and a *Handle* of *StatementHandle*. The
following table lists the SQLSTATE values commonly returned by
**SQLProcedures** and explains each one in the context of this function; the
notation "(DM)" precedes the descriptions of SQLSTATEs returned by the Driver
Manager. The return code associated with each SQLSTATE value is SQL\_ERROR,
unless noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| 24000 | Invalid cursor state | A cursor was open on the *StatementHandle*, and **SQLFetch** or **SQLFetchScroll** had been called. This error is returned by the Driver Manager if **SQLFetch** or **SQLFetchScroll** has not returned SQL_NO_DATA, and is returned by the driver if **SQLFetch** or **SQLFetchScroll** has returned SQL_NO_DATA. A cursor was open on the *StatementHandle*, but **SQLFetch** or **SQLFetchScroll** had not been called. |
| 40001 | Serialization failure | The transaction was rolled back due to a resource deadlock with another transaction. |
| 40003 | Statement completion unknown | The associated connection failed during the execution of this function, and the state of the transaction cannot be determined. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
| HY008 | Operation canceled | Asynchronous processing was enabled for the *StatementHandle*. The function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle*. Then the function was called again on the *StatementHandle*. The function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle* from a different thread in a multithread application. |
| HY009 | Invalid use of null pointer | The SQL\_ATTR\_METADATA\_ID statement attribute was set to SQL\_TRUE, the *CatalogName* argument was a null pointer, and the SQL\_CATALOG\_NAME *InfoType* returns that catalog names are supported. (DM) The SQL\_ATTR\_METADATA\_ID statement attribute was set to SQL\_TRUE, and the *SchemaName* or *ProcName* argument was a null pointer. |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. This asynchronous function was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** was called for the *StatementHandle* and returned SQL_PARAM_DATA_AVAILABLE. This function was called before data was retrieved for all streamed parameters. (DM) An asynchronously executing function (not this one) was called for the *StatementHandle* and was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for the *StatementHandle* and returned SQL_NEED_DATA. This function was called before data was sent for all data-at-execution parameters or columns. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY090 | Invalid string or buffer length | (DM) The value of one of the name length arguments was less than 0 but not equal to SQL\_NTS. The value of one of the name length arguments exceeded the maximum length value for the corresponding name. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see [SQLEndTran Function](sqlendtran-function). |
| HYC00 | Optional feature not implemented | A procedure catalog was specified, and the driver or data source does not support catalogs. A procedure schema was specified, and the driver or data source does not support schemas. A string search pattern was specified for the procedure schema or procedure name, and the data source does not support search patterns for one or more of those arguments. The combination of the current settings of the SQL\_ATTR\_CONCURRENCY and SQL\_ATTR\_CURSOR\_TYPE statement attributes was not supported by the driver or data source. The SQL\_ATTR\_USE\_BOOKMARKS statement attribute was set to SQL\_UB\_VARIABLE, and the SQL\_ATTR\_CURSOR\_TYPE statement attribute was set to a cursor type for which the driver does not support bookmarks. |
| HYT00 | Timeout expired | The query timeout period expired before the data source returned the requested result set. The timeout period is set through **SQLSetStmtAttr**, SQL\_ATTR\_QUERY\_TIMEOUT. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL\_ATTR\_CONNECTION\_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver associated with the *StatementHandle* does not support this function. |
| IM017 | Polling is disabled in asynchronous notification mode | Whenever the notification model is used, polling is disabled. |
| IM018 | **SQLCompleteAsync** has not been called to complete the previous asynchronous operation on this handle. | If the previous function call on the handle returns SQL\_STILL\_EXECUTING and if notification mode is enabled, **SQLCompleteAsync** must be called on the handle to do post-processing and complete the operation. |

### Comments (ordering, renames, result set)

**SQLProcedures** lists all procedures in the requested range. A user may or
may not have permission to execute any of these procedures. To check
accessibility, an application can call **SQLGetInfo** and check the
SQL\_ACCESSIBLE\_PROCEDURES information value. Otherwise, the application must
be able to handle a situation where the user selects a procedure that it
cannot execute. For information about how this information might be used, see
[Procedures](../develop-app/procedures-odbc).

**SQLProcedures** returns the results as a standard result set, ordered by
PROCEDURE\_CAT, PROCEDURE\_SCHEMA, and PROCEDURE\_NAME.

The following columns have been renamed for ODBC 3\*.x\*. The column name
changes do not affect backward compatibility because applications bind by
column number.

| ODBC 2.0 column | ODBC 3\*.x\* column |
| --- | --- |
| PROCEDURE\_QUALIFIER | PROCEDURE\_CAT |
| PROCEDURE \_OWNER | PROCEDURE \_SCHEM |

The *SchemaName* and *ProcName* arguments accept search patterns. For more
information about valid search patterns, see [Pattern Value
Arguments](../develop-app/pattern-value-arguments).

The following table lists the columns in the result set. Additional columns
beyond column 8 (PROCEDURE\_TYPE) can be defined by the driver. An application
should gain access to driver-specific columns by counting down from the end of
the result set rather than specifying an explicit ordinal position. For more
information, see [Data Returned by Catalog
Functions](../develop-app/data-returned-by-catalog-functions).

| Column name | Column number | Data type | Comments |
| --- | --- | --- | --- |
| PROCEDURE\_CAT (ODBC 2.0) | 1 | Varchar | Procedure catalog identifier; NULL if not applicable to the data source. If a driver supports catalogs for some procedures but not for others, such as when the driver retrieves data from different DBMSs, it returns an empty string ("") for those procedures that do not have catalogs. |
| PROCEDURE\_SCHEM (ODBC 2.0) | 2 | Varchar | Procedure schema identifier; NULL if not applicable to the data source. If a driver supports schemas for some procedures but not for others, such as when the driver retrieves data from different DBMSs, it returns an empty string ("") for those procedures that do not have schemas. |
| PROCEDURE\_NAME (ODBC 2.0) | 3 | Varchar not NULL | Procedure identifier. |
| NUM\_INPUT\_PARAMS (ODBC 2.0) | 4 | N/A | Reserved for future use. Applications should not rely on the data returned in these result columns. |
| NUM\_OUTPUT\_PARAMS (ODBC 2.0) | 5 | N/A | Reserved for future use. Applications should not rely on the data returned in these result columns. |
| NUM\_RESULT\_SETS (ODBC 2.0) | 6 | N/A | Reserved for future use. Applications should not rely on the data returned in these result columns. |
| REMARKS (ODBC 2.0) | 7 | Varchar | A description of the procedure. |
| PROCEDURE\_TYPE (ODBC 2.0) | 8 | Smallint | Defines the procedure type: SQL\_PT\_UNKNOWN: It cannot be determined whether the procedure returns a value. SQL\_PT\_PROCEDURE: The returned object is a procedure; that is, it does not have a return value. SQL\_PT\_FUNCTION: The returned object is a function; that is, it has a return value. |

## Scope of this slice

`SQLProcedures` is **sidecar-backed**, like `SQLTables`/`SQLColumns`/
`SQLPrimaryKeys`/`SQLForeignKeys`/`SQLStatistics`: the backend owns the
procedure catalog, the host forwards the three filters verbatim, and the
backend returns the rows. The SQL Server capture is the oracle only for the
call's **shape**: return codes, `SQLSTATE`s, the literal-catalog versus
search-pattern rules, NULL/empty behavior, sequence rules, and the result-set
columns. The captured row values (the SQL Server catalog `flex_odbc_test`, the
`dbo`/`sys` schemas, the `name;group` procedure identifiers, `PROCEDURE_TYPE`
2, and the system-procedure count) are **backend-specific and reference-only**;
no scenario matches `result` and the fixture never pins a row value.

### Argument rules

- `CatalogName` is a **literal value argument**, not a string search pattern.
  A null pointer leaves the catalog unconstrained; `""` denotes procedures
  without a catalog.
- `SchemaName` and `ProcName` are **string search patterns**; a null pointer
  leaves that dimension unconstrained and `""` matches only the empty name.
  `%` matches any string and `_` matches one character.
- `SQL_ATTR_METADATA_ID` is supported at statement and connection scope (phase
  5; `docs/test-specs/phase-5/sql-attributes.md`); the captured scenarios leave
  it at its `SQL_FALSE` default (the sidecar resolves statement setting, else
  connection setting, else `SQL_FALSE`), so the names are ordinary arguments
  and all three may be null. Under effective `SQL_TRUE`, all three are
  identifiers: a null pointer is `HY009` (`CatalogName` included because
  `SQL_CATALOG_NAME` returns `"Y"`), nondelimited text is folded uppercase
  with trailing spaces removed and case-insensitive matching, a `"`-delimited
  string is literal between the delimiters, and `%`/`_` are literal. The
  identifier scenarios are `procedures_metadata_id_true_*` in the phase-5
  attribute spec — no capture.
- A negative name length other than `SQL_NTS` with a non-null name is
  `HY090` (DM).
- An open cursor is `SQL_ERROR`/`24000` checked before any state change; the
  open cursor is not replaced or closed.

### Result-set columns (reference)

Exactly the reference's 8 columns, in this order: `PROCEDURE_CAT`,
`PROCEDURE_SCHEM`, `PROCEDURE_NAME`, `NUM_INPUT_PARAMS`, `NUM_OUTPUT_PARAMS`,
`NUM_RESULT_SETS`, `REMARKS`, `PROCEDURE_TYPE`. The capture returns
`PROCEDURE_CAT`/`PROCEDURE_SCHEM`/`PROCEDURE_NAME` as `SQL_WVARCHAR`,
`NUM_INPUT_PARAMS`/`NUM_OUTPUT_PARAMS`/`NUM_RESULT_SETS` as `SQL_INTEGER`,
`REMARKS` as `SQL_VARCHAR`, and `PROCEDURE_TYPE` as `SQL_SMALLINT`. The host
installs the backend's `Result` unchanged. A driver may define additional
columns beyond column 8.

### Host behavior to pin

- A negative name length other than `SQL_NTS` with a non-null name is
  `HY090` (reference DM).
- Under the baseline's effective `SQL_FALSE`, all three filters may be null;
  under effective `SQL_TRUE` the sidecar answers a null identifier with
  `HY009` (`procedures_metadata_id_true_null_identifiers`).
- An open cursor is `SQL_ERROR`/`24000` checked before any state change; the
  open cursor is not replaced or closed.
- A successful call installs the reply's `Result`/`Page` and opens a cursor,
  clears prepared state (a following `SQLExecute` is `HY010`), and later
  metadata/fetch read the catalog IRD/page.
- A stale or disconnected handle is `SQL_INVALID_HANDLE` (D1); a null handle is
  DM-screened and never reaches the driver.

### Implementation approach (the coder's contract)

- **Wire request.** Add `GetProceduresRequest` with `connection_id`,
  `statement_id`, proto3-optional `catalog`/`schema`/`proc`, plus
  `max_rows = PAGE_SIZE` (500). Field presence is the null-pointer distinction
  for each of the three names; a zero-length string stays present and distinct.
  The envelope request entry is `get_procedures = 31` (29 is
  `get_statistics`, 30 is `cancel`).
- **Reply and follow-up pages.** The backend answers with the existing
  `OperationResponse` `Result`/`Page` shape (8 columns, rows ordered by
  `PROCEDURE_CAT`, `PROCEDURE_SCHEM`, `PROCEDURE_NAME`). Later pages reuse the
  existing `fetch` request, keyed by `(connection_id, statement_id)`.
- **Host.** Validate the statement handle and connection state, run the
  `24000` open-cursor gate, reject a negative name length (other than
  `SQL_NTS`) with `HY090`, forward the three filters verbatim (no host-side
  matching), install the returned `Result`/`Page` on the statement and open a
  cursor, and **clear any prepared state**. A stale/disconnected statement is
  `SQL_INVALID_HANDLE`.
- **Errors.** A transport failure is `08S01` with the sidecar shut down; an
  unexpected or malformed reply is `HY000`; a backend rejection is mapped from
  the operation reply.
- **Sample rows.** The baseline loader creates `dbo.usp_customers` and
  `dbo.usp_orders`; SQL Server reports them as `usp_customers;1` and
  `usp_orders;1`. Those values are backend-specific and reference-only; the
  mock sidecar and the CSV samples pin their own catalog in their own test
  layers, and this fixture never matches them.

### Capture helper

`tools/sqlserver-baseline/Scenarios/ProceduresScenarios.cs`
(`Scenarios.Procedures`) is appended to `Catalog.All` after
`Scenarios.Statistics`, keeping the checked-in JSON insertion-only.
`DataLoader.CreateProcedures` creates the two baseline procedures so the
capture can observe pattern matching instead of only empty result sets.
`ScenarioContext.GetProcedures` records each filter's kind in the step args:

- `catalog`/`schema`/`proc`: `"null"`, `"nts"`, or `"explicit"`.
- `<name>Text`: the ANSI text for the non-null kinds (an empty string is
  recorded as `""`, distinct from a null pointer).
- `<name>Length`: the character count for the `"explicit"` kind only.

On success the helper reads the result set with
`SQLNumResultCols`/`SQLDescribeCol`/`SQLFetch`/`SQLGetData` in the `Run`
customize hook, outside the recorded steps. It stores `columnCount`, the
returned column definitions, the total `rowCount`, and rows whose
`PROCEDURE_NAME` is one of the baseline's two procedures, with the 8 reference
fields. Those values are reference-only and never matched. Scenarios that
exercise the cursor pass `readResult: false`.

## Scenarios

All scenarios live in `tools/sqlserver-baseline/Scenarios/ProceduresScenarios.cs`
(`Scenarios.Procedures`).

- `sql_procedures_all` — all three filters null: every procedure in the
  requested range (the unfiltered list).
- `sql_procedures_catalog` — `CatalogName` `"flex_odbc_test"` (`SQL_NTS`),
  schema/proc null: the loaded database's procedures.
- `sql_procedures_catalog_no_match` — `CatalogName` `"no_such_catalog_xyz"`: a
  successful, empty result set.
- `sql_procedures_catalog_percent_literal` — `CatalogName` `"fl%"`: literal,
  not a search pattern, so a successful empty result.
- `sql_procedures_schema` — `SchemaName` `"dbo"`: the sample schema's
  procedures.
- `sql_procedures_schema_pattern_percent` — `SchemaName` `"d%"`: `%` is a
  wildcard, so it matches `dbo`.
- `sql_procedures_schema_no_match` — `SchemaName` `"no_such_schema_xyz"`: a
  successful, empty result set.
- `sql_procedures_proc` — `ProcName` `"usp_customers"` (`SQL_NTS`): one
  procedure.
- `sql_procedures_proc_pattern_percent` — `ProcName` `"usp_%"`: `%` matches the
  rest of both procedure names.
- `sql_procedures_proc_pattern_underscore` — `ProcName` `"usp_customer_"`:
  `_` matches the final `s`, selecting only `usp_customers`.
- `sql_procedures_proc_no_match` — `ProcName` `"no_such_proc_xyz"`: a
  successful, empty result set.
- `sql_procedures_null_vs_empty` — all-null filters (the unfiltered list), then
  `SQLCloseCursor`, then `ProcName` `""` (successful empty): null vs empty.
- `sql_procedures_negative_length` — `ProcName` `"usp_customers"` with an
  explicit `NameLength3` of `-5`: `HY090`.
- `sql_procedures_open_cursor` — `SQLExecDirect` a SELECT (cursor open, no
  fetch), then call: `24000`.
- `sql_procedures_after_prepare` — prepare a SELECT, call, `SQLCloseCursor`,
  `SQLExecute`: shows the prepared state was cleared (`HY010`).
- `sql_procedures_then_metadata` — call (cursor left untouched), then
  `SQLNumResultCols` and `SQLDescribeCol` on the 8 reference columns.
- `sql_procedures_then_fetch` — call (cursor left untouched), then `SQLFetch`
  and `SQLGetData` for column 1.
- `sql_procedures_after_disconnect` — `SQLDisconnect` then call: D1
  invalidation (`SQL_INVALID_HANDLE`).
- `sql_procedures_stale_handle` — `SQLFreeHandle(STMT)` then call:
  DM-screened use after free.
- `sql_procedures_null_handle` — `SQLProcedures(NULL, ...)`: DM-screened.

## Expected outcomes

Captured from the SQL Server ODBC driver through the Windows Driver Manager.
`Match` is the fixture's matcher policy; `result` is never matched.

| Scenario | Call | Return | SQLSTATE | Match | Classification |
|---|---|---|---|---|---|
| `sql_procedures_all` | `SQLProcedures` (all null) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_procedures_catalog` | `SQLProcedures` (`flex_odbc_test`) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_procedures_catalog_no_match` | `SQLProcedures` (bad catalog) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_procedures_catalog_percent_literal` | `SQLProcedures` (`fl%`) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_procedures_schema` | `SQLProcedures` (`dbo`) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_procedures_schema_pattern_percent` | `SQLProcedures` (`d%`) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_procedures_schema_no_match` | `SQLProcedures` (bad schema) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_procedures_proc` | `SQLProcedures` (`usp_customers`) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_procedures_proc_pattern_percent` | `SQLProcedures` (`usp_%`) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_procedures_proc_pattern_underscore` | `SQLProcedures` (`usp_customer_`) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_procedures_proc_no_match` | `SQLProcedures` (bad proc) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_procedures_null_vs_empty` | `SQLProcedures` (all null) | `SQL_SUCCESS` | — | return | flex / portable |
| | `SQLCloseCursor` | `SQL_SUCCESS` | — | return | |
| | `SQLProcedures` (`""` proc) | `SQL_SUCCESS` | — | return | |
| `sql_procedures_negative_length` | `SQLProcedures` (`NameLength3` -5) | `SQL_ERROR` | `HY090` | return, sql_state | flex / dm |
| `sql_procedures_open_cursor` | `SQLExecDirect` | `SQL_SUCCESS` | — | return | flex / portable |
| | `SQLProcedures` | `SQL_ERROR` | `24000` | return, sql_state | |
| `sql_procedures_after_prepare` | `SQLPrepare` | `SQL_SUCCESS` | — | return | flex / portable |
| | `SQLProcedures` | `SQL_SUCCESS` | — | return | |
| | `SQLCloseCursor` | `SQL_SUCCESS` | — | return | |
| | `SQLExecute` | `SQL_ERROR` | `HY010` | return, sql_state | |
| `sql_procedures_then_metadata` | `SQLProcedures` | `SQL_SUCCESS` | — | return | flex / portable |
| | `SQLNumResultCols` | `SQL_SUCCESS` | — | return | |
| | `SQLDescribeCol` 1–8 | `SQL_SUCCESS` | — | return | |
| `sql_procedures_then_fetch` | `SQLProcedures` | `SQL_SUCCESS` | — | return | flex / portable |
| | `SQLFetch` | `SQL_SUCCESS` | — | return | |
| | `SQLGetData` col 1 | `SQL_SUCCESS` | — | return | |
| `sql_procedures_after_disconnect` | `SQLDisconnect` | `SQL_SUCCESS` | — | return, sql_state | flex / portable |
| | `SQLProcedures` | `SQL_INVALID_HANDLE` | — | return, sql_state | |
| `sql_procedures_stale_handle` | `SQLFreeHandle(STMT)` | `SQL_SUCCESS` | — | return | flex / dm |
| | `SQLProcedures` | `SQL_INVALID_HANDLE` | — | return | |
| `sql_procedures_null_handle` | `SQLProcedures(NULL, ...)` | `SQL_INVALID_HANDLE` | — | return | flex / dm |

Captured values recorded for reference only (never matched):

| Scenario | Captured result |
|---|---|
| `sql_procedures_all`, `sql_procedures_catalog` | 8 columns; 1592 rows (the two baseline procedures plus the `sys`-schema system procedures); the kept rows are `usp_customers;1` and `usp_orders;1` |
| `sql_procedures_catalog_no_match`, `sql_procedures_catalog_percent_literal`, `sql_procedures_schema_no_match`, `sql_procedures_proc_no_match` | 8 columns; 0 rows |
| `sql_procedures_schema`, `sql_procedures_schema_pattern_percent` | 8 columns; 2 rows (the sample pair) |
| `sql_procedures_proc`, `sql_procedures_proc_pattern_underscore` | 8 columns; 1 row (`usp_customers;1`) |
| `sql_procedures_proc_pattern_percent` | 8 columns; 2 rows (the sample pair) |
| `sql_procedures_null_vs_empty` | all null: 1592 rows; `""`: 8 columns, 0 rows |
| `sql_procedures_negative_length` | `[Microsoft][ODBC Driver Manager] Invalid string or buffer length` |
| `sql_procedures_open_cursor` | `[Microsoft][ODBC SQL Server Driver]Invalid cursor state` |
| `sql_procedures_after_prepare` | `SQLExecute` `HY010` (message not matched) |
| `sql_procedures_then_metadata` | `SQLNumResultCols` 8; `SQLDescribeCol` 1–8 all `SQL_SUCCESS` |
| `sql_procedures_then_fetch` | first row column 1 is `flex_odbc_test` |
| `sql_procedures_after_disconnect`, `sql_procedures_stale_handle`, `sql_procedures_null_handle` | `SQL_INVALID_HANDLE`, origin `dm` |

Captured row shape (all reference-only): `PROCEDURE_CAT` `flex_odbc_test`,
`PROCEDURE_SCHEM` `dbo`, `PROCEDURE_NAME` `usp_customers;1`/`usp_orders;1`,
`NUM_INPUT_PARAMS`/`NUM_OUTPUT_PARAMS`/`NUM_RESULT_SETS` `-1`, `REMARKS` null,
`PROCEDURE_TYPE` `2`.

## Replay plan

- **`DriverApi` surface.** Add a `procedures(statement, catalog, schema, proc)`
  method named after the entrypoint (`SQLProcedures` → `procedures`), with each
  filter represented by the existing `FilterArg` decoding so a null pointer, a
  NUL-terminated buffer, and an explicit length can be passed.
- **Call decoding.** The handle is `"stmt"`/`"null"`; a null handle goes to the
  driver and returns `SQL_INVALID_HANDLE`. The three filters decode from
  `catalog`/`schema`/`proc` (with the recorded `*Text`/`*Length`). No result
  summary is needed: the fixture matches only `return`/`sql_state`; the
  recorded `result` is reference-only. Later metadata/fetch steps read the
  cursor through the existing methods.
- **Registry.** `"SQLProcedures"` is added to `KNOWN_CALLS` in
  `test-harness/src/function_baseline_replay.rs` and is deliberately **not** in
  `SUPPORTED_CALLS` in the fixture commit. When the entrypoint lands, add it to
  `SUPPORTED_CALLS` with an `execute_step` arm.
- **`PENDING_REPLAY`.** No explicit entries are added. The 17 flex/portable
  scenarios are auto-pending on the missing replay mapping (the
  `classify_scenario` reason: `SQLProcedures` has no replay mapping yet); the
  three `dm` scenarios never replay. The harness tests stay green.
- **Golden list.** When the mapping lands and the 17 scenarios go green, add
  them to `replayable_scenarios_are_the_expected_set` in
  `test-harness/src/function_baseline_replay.rs` in the same commit; that test
  deliberately fails until the new replayable set is acknowledged.
- **Assertions.** `step_matches`; `match` is `["return"]` for every successful
  call and `["return", "sql_state"]` for the `HY090`, `24000`, and `HY010`
  errors and for the `SQL_INVALID_HANDLE` after-disconnect step. No `result`
  field is matched.
- **Value policy.** The fixture never pins a row value, procedure identifier,
  `PROCEDURE_TYPE` code, or total row count. The mock and CSV samples expose
  their own procedure catalog and pin their rows in their own test layers.

Per-scenario replay outcome:

| Scenario | Now | After `SQLProcedures` lands |
|---|---|---|
| `sql_procedures_all` | pending (no mapping) | green |
| `sql_procedures_catalog` | pending | green |
| `sql_procedures_catalog_no_match` | pending | green (successful empty result) |
| `sql_procedures_catalog_percent_literal` | pending | green (successful empty result) |
| `sql_procedures_schema` | pending | green |
| `sql_procedures_schema_pattern_percent` | pending | green |
| `sql_procedures_schema_no_match` | pending | green (successful empty result) |
| `sql_procedures_proc` | pending | green |
| `sql_procedures_proc_pattern_percent` | pending | green |
| `sql_procedures_proc_pattern_underscore` | pending | green |
| `sql_procedures_proc_no_match` | pending | green (successful empty result) |
| `sql_procedures_null_vs_empty` | pending | green (unfiltered list, then empty) |
| `sql_procedures_open_cursor` | pending | green (`SQL_ERROR`/`24000`) |
| `sql_procedures_after_prepare` | pending | green (`SQLExecute` `HY010`) |
| `sql_procedures_then_metadata` | pending | green (metadata reads the catalog IRD) |
| `sql_procedures_then_fetch` | pending | green (fetch/get-data read the catalog page) |
| `sql_procedures_after_disconnect` | pending | green (`SQL_INVALID_HANDLE`) |
| `sql_procedures_negative_length` | never replays (dm) | never replays; host-only test pins `HY090` |
| `sql_procedures_stale_handle` | never replays (dm) | never replays; host-only test pins `SQL_INVALID_HANDLE` |
| `sql_procedures_null_handle` | never replays (dm) | never replays; host-only test pins `SQL_INVALID_HANDLE` |

## Conflicts / pending

- **No reference/capture conflict.** The literal `CatalogName` (`fl%` returns
  nothing), the `%`/`_` `SchemaName`/`ProcName` patterns, the all-null
  unfiltered list, the `HY090` negative length, the open-cursor `24000`, and
  the prepared-state clearing all agree between the reference and the capture.
- **`HY090` is DM-produced but the tool records `origin` as `driver`.** The
  message is `[Microsoft][ODBC Driver Manager] ...` and the reference annotates
  it (DM); the origin heuristic labels any diagnostic attached to a valid
  statement handle as `driver`. The scenario is classified `portability = "dm"`
  (the `SQLPrimaryKeys`/`SQLForeignKeys`/`SQLStatistics` precedent), so the
  recorded `origin` label does not change replay policy.
- **SQL Server returns wide character columns.** `PROCEDURE_CAT`,
  `PROCEDURE_SCHEM`, and `PROCEDURE_NAME` are `SQL_WVARCHAR` where the
  reference says `Varchar`. This is a permitted driver-defined metadata choice,
  not a capture/reference conflict.
- **SQL Server appends the procedure group.** `PROCEDURE_NAME` is the driver's
  `name;group` identifier (`usp_customers;1`), and `PROCEDURE_TYPE` is `2` for
  both stored procedures. The reference does not forbid the identifier form;
  `SQL_PT_FUNCTION` (2) means the object has a return value, which a SQL Server
  procedure does (its integer return code). Both values are captured
  reference-only and never matched.
- **The reserved `NUM_*` columns are `-1`.** The reference marks columns 4–6
  "Reserved for future use"; the capture returns `-1` (SQL_NULL_DATA-like
  sentinel text is not used). Recorded only.
- **The unfiltered list includes `sys`-schema system procedures.** SQL Server's
  `SQLProcedures` returns 1592 rows for an unconstrained catalog, including the
  current database's system procedures. The helper keeps only the two baseline
  procedures; the total is recorded reference-only.
- **Baseline fixture change.** `DataLoader.CreateProcedures` adds
  `dbo.usp_customers` and `dbo.usp_orders` (and drops them on reload) so the
  capture can pin pattern matching and the eight column values. This changes
  no table, query, or existing catalog capture.
- **Pending replay dependency.** The 17 flex/portable scenarios stay
  auto-pending until the host entrypoint, replay mapping, mock, and sample
  backends land. No explicit `PENDING_REPLAY` entry and no `docs/archive/deferred.md`
  entry are added for them (the `SQLPrimaryKeys`/`SQLForeignKeys`/
  `SQLStatistics` fixture precedent).
