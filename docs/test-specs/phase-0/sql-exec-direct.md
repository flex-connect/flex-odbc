# SQLExecDirect (Phase 0)

This spec covers the Phase 0 `SQLExecDirect` slice. The four Phase 0 scenarios
were captured from `odbc32.dll` (the Driver Manager) against the SQL Server
driver; the existing `exec_direct_*` scenarios were already in the catalog.
Those captures, the expected-outcomes table, and the replay classification
below are unchanged. This revision adds the protocol-spine contract for task
`0-sql-exec-direct-status`: `OperationResponse` gains an explicit status so a
reply can express `SQL_NO_DATA` and `SQL_SUCCESS_WITH_INFO`, and the host maps
it. The PR adds no SQL Server capture and no baseline scenario.

## Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlexecdirect-function?view=sql-server-ver17

## Reference digest

Verbatim from the page above, fetched once on 2026-12-08. Do not paraphrase.

### Returns

SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_NEED\_DATA, SQL\_STILL\_EXECUTING, SQL\_ERROR, SQL\_NO\_DATA, SQL\_INVALID\_HANDLE, or SQL\_PARAM\_DATA\_AVAILABLE.

### SQLSTATE

When **SQLExecDirect** returns either SQL\_ERROR or SQL\_SUCCESS\_WITH\_INFO, an associated SQLSTATE value can be obtained by calling **SQLGetDiagRec** with a *HandleType* of SQL\_HANDLE\_STMT and a *Handle* of *StatementHandle*. The following table lists the SQLSTATE values commonly returned by **SQLExecDirect** and explains each one in the context of this function; the notation "(DM)" precedes the descriptions of SQLSTATEs returned by the Driver Manager. The return code associated with each SQLSTATE value is SQL\_ERROR, unless noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 01001 | Cursor operation conflict | \**StatementText* contained a positioned update or delete statement, and no rows or more than one row were updated or deleted. (For more information about updates to more than one row, see the description of the SQL\_ATTR\_SIMULATE\_CURSOR *Attribute* in **SQLSetStmtAttr**.) (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 01003 | NULL value eliminated in set function | The argument *StatementText* contained a set function (such as **AVG**, **MAX**, **MIN**, and so on), but not the **COUNT** set function, and NULL argument values were eliminated before the function was applied. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 01004 | String data, right truncated | String or binary data returned for an input/output or output parameter resulted in the truncation of nonblank character or non-NULL binary data. If it was a string value, it was right-truncated. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 01006 | Privilege not revoked | \**StatementText* contained a **REVOKE** statement, and the user did not have the specified privilege. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 01007 | Privilege not granted | *\*StatementText* was a **GRANT** statement, and the user could not be granted the specified privilege. |
| 01S02 | Option value changed | A specified statement attribute was invalid because of implementation working conditions, so a similar value was temporarily substituted. (**SQLGetStmtAttr** can be called to determine what the temporarily substituted value is.) The substitute value is valid for the *StatementHandle* until the cursor is closed, at which point the statement attribute reverts to its previous value. The statement attributes that can be changed are: SQL\_ ATTR\_CONCURRENCY SQL\_ ATTR\_CURSOR\_TYPE SQL\_ ATTR\_KEYSET\_SIZE SQL\_ ATTR\_MAX\_LENGTH SQL\_ ATTR\_MAX\_ROWS SQL\_ ATTR\_QUERY\_TIMEOUT SQL\_ ATTR\_SIMULATE\_CURSOR (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 01S07 | Fractional truncation | The data returned for an input/output or output parameter was truncated such that the fractional part of a numeric data type was truncated or the fractional portion of the time component of a time, timestamp, or interval data type was truncated. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 07002 | COUNT field incorrect | The number of parameters specified in **SQLBindParameter** was less than the number of parameters in the SQL statement contained in \**StatementText*.**SQLBindParameter** was called with *ParameterValuePtr* set to a null pointer, *StrLen\_or\_IndPtr* not set to SQL\_NULL\_DATA or SQL\_DATA\_AT\_EXEC, and *InputOutputType* not set to SQL\_PARAM\_OUTPUT, so that the number of parameters specified in **SQLBindParameter** was greater than the number of parameters in the SQL statement contained in \**StatementText*. |
| 07006 | Restricted data type attribute violation | The data value identified by the *ValueType* argument in **SQLBindParameter** for the bound parameter could not be converted to the data type identified by the *ParameterType* argument in **SQLBindParameter**. The data value returned for a parameter bound as SQL\_PARAM\_INPUT\_OUTPUT or SQL\_PARAM\_OUTPUT could not be converted to the data type identified by the *ValueType* argument in **SQLBindParameter**. (If the data values for one or more rows could not be converted but one or more rows were successfully returned, this function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 07007 | Restricted parameter value violation | The parameter type SQL\_PARAM\_INPUT\_OUTPUT\_STREAM is only used for a parameter that sends and receives data in parts. An input bound buffer is not allowed for this parameter type. This error will occur when the parameter type is SQL\_PARAM\_INPUT\_OUTPUT, and when the \**StrLen\_or\_IndPtr* specified in **SQLBindParameter** is not equal to SQL\_NULL\_DATA, SQL\_DEFAULT\_PARAM, SQL\_LEN\_DATA\_AT\_EXEC(len), or SQL\_DATA\_AT\_EXEC. |
| 07S01 | Invalid use of default parameter | A parameter value, set with **SQLBindParameter**, was SQL\_DEFAULT\_PARAM, and the corresponding parameter did not have a default value. |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| 21S01 | Insert value list does not match column list | \**StatementText* contained an **INSERT** statement, and the number of values to be inserted did not match the degree of the derived table. |
| 21S02 | Degree of derived table does not match column list | \**StatementText* contained a **CREATE VIEW** statement, and the unqualified column list (the number of columns specified for the view in the *column-identifier* arguments of the SQL statement) contained more names than the number of columns in the derived table defined by the *query-specification* argument of the SQL statement. |
| 22001 | String data, right truncation | The assignment of a character or binary value to a column resulted in the truncation of nonblank character data or non-null binary data. |
| 22002 | Indicator variable required but not supplied | NULL data was bound to an output parameter whose *StrLen\_or\_IndPtr* set by **SQLBindParameter** was a null pointer. |
| 22003 | Numeric value out of range | \**StatementText* contained a SQL statement that contained a bound numeric parameter or literal, and the value caused the whole (as opposed to fractional) part of the number to be truncated when assigned to the associated table column. Returning a numeric value (as numeric or string) for one or more input/output or output parameters would have caused the whole (as opposed to fractional) part of the number to be truncated. |
| 22007 | Invalid datetime format | \**StatementText* contained a SQL statement that contained a date, time, or timestamp structure as a bound parameter, and the parameter was, respectively, an invalid date, time, or timestamp. An input/output or output parameter was bound to a date, time, or timestamp C structure, and a value in the returned parameter was, respectively, an invalid date, time, or timestamp. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 22008 | Datetime field overflow | \**StatementText* contained a SQL statement that contained a datetime expression that, when computed, resulted in a date, time, or timestamp structure that was invalid. A datetime expression computed for an input/output or output parameter resulted in a date, time, or timestamp C structure that was invalid. |
| 22012 | Division by zero | \**StatementText* contained a SQL statement that contained an arithmetic expression that caused division by zero. An arithmetic expression calculated for an input/output or output parameter resulted in division by zero. |
| 22015 | Interval field overflow | *\*StatementText* contained an exact numeric or interval parameter that, when converted to an interval SQL data type, caused a loss of significant digits.*\*StatementText* contained an interval parameter with more than one field that, when converted to a numeric data type in a column, had no representation in the numeric data type.*\*StatementText* contained parameter data that was assigned to an interval SQL type, and there was no representation of the value of the C type in the interval SQL type. Assigning an input/output or output parameter that was an exact numeric or interval SQL type to an interval C type caused a loss of significant digits. When an input/output or output parameter was assigned to an interval C structure, there was no representation of the data in the interval data structure. |
| 22018 | Invalid character value for cast specification | *\*StatementText* contained a C type that was an exact or approximate numeric, a datetime, or an interval data type; the SQL type of the column was a character data type; and the value in the column was not a valid literal of the bound C type. When an input/output or output parameter was returned, the SQL type was an exact or approximate numeric, a datetime, or an interval data type; the C type was SQL\_C\_CHAR; and the value in the column was not a valid literal of the bound SQL type. |
| 22019 | Invalid escape character | \**StatementText* contained a SQL statement that contained a **LIKE** predicate with an **ESCAPE** in the **WHERE** clause, and the length of the escape character following **ESCAPE** was not equal to 1. |
| 22025 | Invalid escape sequence | \**StatementText* contained a SQL statement that contained "**LIKE***pattern value***ESCAPE***escape character*" in the **WHERE** clause, and the character following the escape character in the pattern value was not one of "%" or "\_". |
| 23000 | Integrity constraint violation | \**StatementText* contained a SQL statement that contained a parameter or literal. The parameter value was NULL for a column defined as NOT NULL in the associated table column, a duplicate value was supplied for a column constrained to contain only unique values, or some other integrity constraint was violated. |
| 24000 | Invalid cursor state | A cursor was positioned on the *StatementHandle* by **SQLFetch** or **SQLFetchScroll**. This error is returned by the Driver Manager if **SQLFetch** or **SQLFetchScroll** has not returned SQL\_NO\_DATA, and is returned by the driver if **SQLFetch** or **SQLFetchScroll** has returned SQL\_NO\_DATA. A cursor was open but not positioned on the *StatementHandle*. \**StatementText* contained a positioned update or delete statement, and the cursor was positioned before the start of the result set or after the end of the result set. |
| 34000 | Invalid cursor name | \**StatementText* contained a positioned update or delete statement, and the cursor referenced by the statement being executed was not open. |
| 3D000 | Invalid catalog name | The catalog name specified in *StatementText* was invalid. |
| 3F000 | Invalid schema name | The schema name specified in *StatementText* was invalid. |
| 40001 | Serialization failure | The transaction was rolled back due to a resource deadlock with another transaction. |
| 40003 | Statement completion unknown | The associated connection failed during the execution of this function, and the state of the transaction cannot be determined. |
| 42000 | Syntax error or access violation | \**StatementText* contained a SQL statement that was not preparable or contained a syntax error. The user did not have permission to execute the SQL statement contained in \**StatementText*. |
| 42S01 | Base table or view already exists | \**StatementText* contained a **CREATE TABLE** or **CREATE VIEW** statement, and the table name or view name specified already exists. |
| 42S02 | Base table or view not found | \**StatementText* contained a **DROP TABLE** or a **DROP VIEW** statement, and the specified table name or view name did not exist. \**StatementText* contained an **ALTER TABLE** statement, and the specified table name did not exist. \**StatementText* contained a **CREATE VIEW** statement, and a table name or view name defined by the query specification did not exist. \**StatementText* contained a **CREATE INDEX** statement, and the specified table name did not exist. \**StatementText* contained a **GRANT** or **REVOKE** statement, and the specified table name or view name did not exist. \**StatementText* contained a **SELECT** statement, and a specified table name or view name did not exist. \**StatementText* contained a **DELETE**, **INSERT**, or **UPDATE** statement, and the specified table name did not exist. \**StatementText* contained a **CREATE TABLE** statement, and a table specified in a constraint (referencing a table other than the one being created) did not exist. \**StatementText* contained a **CREATE SCHEMA** statement, and a specified table name or view name did not exist. |
| 42S11 | Index already exists | \**StatementText* contained a **CREATE INDEX** statement, and the specified index name already existed. \**StatementText* contained a **CREATE SCHEMA** statement, and the specified index name already existed. |
| 42S12 | Index not found | \**StatementText* contained a **DROP INDEX** statement, and the specified index name did not exist. |
| 42S21 | Column already exists | \**StatementText* contained an **ALTER TABLE** statement, and the column specified in the **ADD** clause is not unique or identifies an existing column in the base table. |
| 42S22 | Column not found | \**StatementText* contained a **CREATE INDEX** statement, and one or more of the column names specified in the column list did not exist. \**StatementText* contained a **GRANT** or **REVOKE** statement, and a specified column name did not exist. \**StatementText* contained a **SELECT**, **DELETE**, **INSERT**, or **UPDATE** statement, and a specified column name did not exist. \**StatementText* contained a **CREATE TABLE** statement, and a column specified in a constraint (referencing a table other than the one being created) did not exist. \**StatementText* contained a **CREATE SCHEMA** statement, and a specified column name did not exist. |
| 44000 | WITH CHECK OPTION violation | The argument *StatementText* contained an **INSERT** statement performed on a viewed table or a table derived from the viewed table that was created by specifying **WITH CHECK OPTION**, such that one or more rows affected by the **INSERT** statement will no longer be present in the viewed table. The argument *StatementText* contained an **UPDATE** statement performed on a viewed table or a table derived from the viewed table that was created by specifying **WITH CHECK OPTION**, such that one or more rows affected by the **UPDATE** statement will no longer be present in the viewed table. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
| HY008 | Operation canceled | Asynchronous processing was enabled for the *StatementHandle*. The function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle*. Then the function was called again on the *StatementHandle*. The function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle* from a different thread in a multithread application. |
| HY009 | Invalid use of null pointer | (DM) \**StatementText* was a null pointer. |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. This asynchronous function was still executing when the **SQLExecDirect** function was called. (DM) **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** was called for the *StatementHandle* and returned SQL\_PARAM\_DATA\_AVAILABLE. This function was called before data was retrieved for all streamed parameters. (DM) An asynchronously executing function (not this one) was called for the *StatementHandle* and was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for the *StatementHandle* and returned SQL\_NEED\_DATA. This function was called before data was sent for all data-at-execution parameters or columns. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY090 | Invalid string or buffer length | (DM) The argument *TextLength* was less than or equal to 0 but not equal to SQL\_NTS. A parameter value, set with **SQLBindParameter**, was a null pointer, and the parameter length value was not 0, SQL\_NULL\_DATA, SQL\_DATA\_AT\_EXEC, SQL\_DEFAULT\_PARAM, or less than or equal to SQL\_LEN\_DATA\_AT\_EXEC\_OFFSET. A parameter value, set with **SQLBindParameter**, was not a null pointer; the C data type was SQL\_C\_BINARY or SQL\_C\_CHAR; and the parameter length value was less than 0 but was not SQL\_NTS, SQL\_NULL\_DATA, SQL\_DATA\_AT\_EXEC, SQL\_DEFAULT\_PARAM, or less than or equal to SQL\_LEN\_DATA\_AT\_EXEC\_OFFSET. A parameter length value bound by **SQLBindParameter** was set to SQL\_DATA\_AT\_EXEC; the SQL type was either SQL\_LONGVARCHAR, SQL\_LONGVARBINARY, or a long data source-specific data type; and the SQL\_NEED\_LONG\_DATA\_LEN information type in **SQLGetInfo** was "Y". |
| HY105 | Invalid parameter type | The value specified for the argument *InputOutputType* in **SQLBindParameter** was SQL\_PARAM\_OUTPUT, and the parameter was an input parameter. |
| HY109 | Invalid cursor position | \**StatementText* contained a positioned update or delete statement, and the cursor was positioned (by **SQLSetPos** or **SQLFetchScroll**) on a row that had been deleted or could not be fetched. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see [SQLEndTran Function](sqlendtran-function). |
| HYC00 | Optional feature not implemented | The combination of the current settings of the SQL\_ATTR\_CONCURRENCY and SQL\_ATTR\_CURSOR\_TYPE statement attributes was not supported by the driver or data source. The SQL\_ATTR\_USE\_BOOKMARKS statement attribute was set to SQL\_UB\_VARIABLE, and the SQL\_ATTR\_CURSOR\_TYPE statement attribute was set to a cursor type for which the driver does not support bookmarks. |
| HYT00 | Timeout expired | The query timeout period expired before the data source returned the result set. The timeout period is set through **SQLSetStmtAttr**, SQL\_ATTR\_QUERY\_TIMEOUT. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL\_ATTR\_CONNECTION\_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver associated with the *StatementHandle* does not support the function. |
| IM017 | Polling is disabled in asynchronous notification mode | Whenever the notification model is used, polling is disabled. |
| IM018 | **SQLCompleteAsync** has not been called to complete the previous asynchronous operation on this handle. | If the previous function call on the handle returns SQL\_STILL\_EXECUTING and if notification mode is enabled, **SQLCompleteAsync** must be called on the handle to do post-processing and complete the operation. |

### Argument rules

*StatementHandle* [Input] Statement handle.

*StatementText* [Input] SQL statement to be executed.

*TextLength* [Input] Length of \**StatementText* in characters.

Applicable SQLSTATE (DM) rules, verbatim from the table above:

- `HY009` -(DM) \**StatementText* was a null pointer.
- `HY090` -(DM) The argument *TextLength* was less than or equal to 0 but not equal to SQL\_NTS.

### Comments relevant to this PR

Verbatim from the page's **Comments** section:

- After a successful call to **SQLExecDirect** that returns a result set (such as from a **SELECT** statement), the statement handle is positioned before the first row of the result set. You can then call **SQLFetch** or **SQLFetchScroll** to retrieve rows, or call **SQLRowCount** to determine the number of affected rows for **INSERT**, **UPDATE**, or **DELETE** statements.
- If **SQLExecDirect** executes a searched update, insert, or delete statement that doesn't affect any rows at the data source, the call to **SQLExecDirect** returns SQL\_NO\_DATA.
- If bookmarks are turned on and a query is executed that can't support bookmarks, the driver should attempt to coerce the environment to one that supports bookmarks by changing an attribute value and returning SQLSTATE 01S02 (Option value changed). If the attribute can't be changed, the driver should return SQLSTATE HY024 (Invalid attribute value).

### What the reference settles for this PR

- **`SQL_NO_DATA` is a normal outcome with no diagnostic.** The Returns list
  includes it, and the searched update/insert/delete sentence above is its only
  described cause. No SQLSTATE row describes zero-row searched DML, and the
  Diagnostics paragraph scopes associated SQLSTATEs to `SQL_ERROR` and
  `SQL_SUCCESS_WITH_INFO` only. The host therefore posts **no** diagnostic
  record for `SQL_NO_DATA`; the statement is executed with no result set.
- **`SQL_SUCCESS_WITH_INFO` is a successful call carrying an informational
  SQLSTATE.** The Diagnostics paragraph requires an associated SQLSTATE for it,
  obtainable through `SQLGetDiagRec`; `01000` and `01S02` are the reference's
  examples relevant here. A successful payload install is the same as
  `SQL_SUCCESS`.
- **`01S02` is the option-value-changed warning.** The driver's own
  `SQLSetStmtAttr` substitution already returns `SQL_SUCCESS_WITH_INFO`/`01S02`;
  this PR makes the same outcome expressible on an `exec_direct` reply so the
  wire shape and the host mapping agree.
- **`SQL_ERROR` carries a diagnostic.** `HY000` is the general fallback when the
  sidecar supplies no SQLSTATE.

## Scenarios

Existing Phase 0 capture (unchanged; the status-shape PR adds none):

- `exec_direct_valid_select` (flex / portable) — a valid `SELECT` executed
  directly returns `SQL_SUCCESS`.
- `exec_direct_invalid_sql` (capture-only / server) — an unknown table returns
  the server's `SQL_ERROR`/`42S02`; never replayed.
- `exec_direct_before_connect` (flex / portable) — `SQLDisconnect` invalidates
  live statement handles, so `SQLExecDirect` then returns
  `SQL_INVALID_HANDLE`.
- `execute_after_exec_direct` (flex / portable) — `SQLExecute` after a
  successful `SQLExecDirect` is `SQL_ERROR`/`HY010`.

Added by the Phase 0 fixture commit (appended to the `Statement` domain list
after `free_handle_stmt_with_open_cursor`, so the catalog order is
insertion-only):

- `exec_direct_empty_string` (flex / portable) — `SQLExecDirect` with a
  non-null, zero-length statement text returns `SQL_SUCCESS`.
- `exec_direct_null_sql` (flex / dm) — a null `StatementText` pointer returns
  `SQL_ERROR`/`HY009` from the Driver Manager. The Driver Manager screens the
  call before the driver, so this scenario is reference-only and never
  replays.
- `exec_direct_explicit_length` (flex / portable) — a non-`SQL_NTS`
  `TextLength` of 8 over the text `SELECT 1 -- ignored` is honored: only
  `SELECT 1` (the `executedText` prefix the length covers) is executed and the
  call returns `SQL_SUCCESS`.
- `exec_direct_after_prepare` (flex / portable) — `SQLPrepare` followed by
  `SQLExecDirect` on the same statement succeeds.

`SQLExecDirect` is also an asserted step in other catalog scenarios:

- `free_handle_stmt_with_open_cursor` — executes, fetches, then
  `SQLFreeHandle(SQL_HANDLE_STMT)`; pending on `SQLFetch`.
- `free_stmt_close_with_open_cursor` — executes, fetches, then
  `SQLFreeStmt(SQL_CLOSE)`; pending on `SQLFetch`/`SQLFreeStmt`.
- `num_result_cols_after_execute` — executes, then `SQLNumResultCols`; pending
  on `SQLNumResultCols`.

None of these adds a new `SQLExecDirect` behavior; they are listed so the coder
knows their `exec_direct` steps must replay once the later entrypoints land.

## Expected outcomes

From `test-data/expected/function-baselines.json`. Only the scenario's
own assert steps are asserted; setup steps are skipped by the matcher
(`role: "setup"`).

| Scenario | Step id | Call | Return | SQLSTATE | Match |
|---|---|---|---|---|---|
| `exec_direct_valid_select` | `exec_direct` | `SQLExecDirect(stmt, "select customer_id, name from customers order by customer_id")` | `SQL_SUCCESS` | — | return |
| `exec_direct_invalid_sql` | `exec_direct` | `SQLExecDirect(stmt, "select * from missing_table")` | `SQL_ERROR` | `42S02` | return, sql_state |
| `exec_direct_before_connect` | `exec_direct` | `SQLExecDirect(stmt, "select customer_id, name from customers order by customer_id")` | `SQL_INVALID_HANDLE` | — | return |
| `execute_after_exec_direct` | `exec_direct` | `SQLExecDirect(stmt, "select customer_id, name from customers order by customer_id")` | `SQL_SUCCESS` | — | return |
| `execute_after_exec_direct` | `execute` | `SQLExecute(stmt)` | `SQL_ERROR` | `HY010` | return, sql_state |
| `exec_direct_empty_string` | `exec_direct` | `SQLExecDirect(stmt, "")` | `SQL_SUCCESS` | — | return, sql_state |
| `exec_direct_null_sql` | `exec_direct` | `SQLExecDirect(stmt, NULL)` | `SQL_ERROR` | `HY009` | return, sql_state |
| `exec_direct_explicit_length` | `exec_direct` | `SQLExecDirect(stmt, "SELECT 1 -- ignored", TextLength = 8)` | `SQL_SUCCESS` | — | return |
| `exec_direct_after_prepare` | `prepare` | `SQLPrepare(stmt, "select customer_id from customers order by customer_id")` | `SQL_SUCCESS` | — | return |
| `exec_direct_after_prepare` | `exec_direct` | `SQLExecDirect(stmt, "select customer_id, name from customers order by customer_id")` | `SQL_SUCCESS` | — | return |

Captured (unmatched) detail for the new scenarios:

- `exec_direct_empty_string`: args `{handle: "stmt", sql: ""}`; the empty text
  is a non-null pointer with `SQL_NTS`, and SQL Server accepts it.
- `exec_direct_null_sql`: args `{handle: "stmt", sql: null, diagnostic: "first"}`;
  the message is the Driver Manager's `Invalid argument value`, recorded but
  never matched (D9).
- `exec_direct_explicit_length`: args
  `{handle: "stmt", sql: "SELECT 1 -- ignored", textLength: 8, executedText: "SELECT 1"}`.
  The capture tool passes the full text buffer with `TextLength = 8`; the
  `executedText` prefix documents exactly which portion the length covers.
  Existing NTS `exec_direct` steps keep the two-key args shape
  `{handle, sql}` byte-for-byte.
- `exec_direct_after_prepare`: the `prepare` step executes
  `select customer_id from customers order by customer_id`; the `exec_direct`
  step executes `select customer_id, name from customers order by customer_id`.
  Only the two return codes are captured; no later call observes what happens
  to the previously prepared statement, so this spec does not assert
  replacement semantics.

The setup `connect` step in every scenario returns `SQL_SUCCESS_WITH_INFO` with
the SQL Server `01000` informational records (changed database/language); it is
`role: "setup"` and matched only on `return`. No SQL Server message text or
native error is asserted by this slice.

## Status shape (this PR)

The protocol change is exactly this addition to `proto/driver.proto`
(`OperationResponse` currently uses fields 1, 2, 3, 4, 6, and 7; 5 is reserved,
so 8 is free):

```proto
enum OperationStatus {
  OPERATION_STATUS_UNSPECIFIED = 0;   // fall back to `success`
  OPERATION_STATUS_SUCCESS = 1;
  OPERATION_STATUS_SUCCESS_WITH_INFO = 2;
  OPERATION_STATUS_NO_DATA = 3;
  OPERATION_STATUS_ERROR = 4;
}
// OperationResponse gains: OperationStatus status = 8
```

Contract rules the mapping must satisfy:

- **Back-compat.** `success = 1` stays for protocol-v1 sidecars. A sidecar that
  sets `status` also sets `success = true` for `SUCCESS` and
  `SUCCESS_WITH_INFO`, and `false` for `NO_DATA` and `ERROR`. The host reads
  `status` when it is not `UNSPECIFIED` and falls back to `success` only when it
  is `UNSPECIFIED` (`true` → `SUCCESS`, `false` → the existing error mapping).
- **SUCCESS → `SQL_SUCCESS`.** Post no diagnostic.
- **SUCCESS_WITH_INFO → `SQL_SUCCESS_WITH_INFO`.** Install any `Result`/`Page`
  exactly like `SUCCESS`; post the reply's `sql_state` (default `"01000"` only
  when empty) and `error_message` as diagnostic record 1; return
  `SQL_SUCCESS_WITH_INFO`.
- **NO_DATA → `SQL_NO_DATA`.** Post no diagnostic. Treat the statement as
  executed with no result set: clear the result/IRD like a successful
  no-result-payload reply and mark it executed. Keep the existing direct
  non-query row-count rule unchanged (the direct `SQLExecDirect` non-query
  count, `-1`); the searched-DML affected-row count belongs to task
  `1-sql-row-count-searched-dml`.
- **ERROR → `SQL_ERROR`.** Post `sql_state` (default `"HY000"`) and
  `error_message` (default the existing message) as today.
- **UNSPECIFIED → today's behavior** derived from `success`.
- **No disagreement between the mapper and the install path.** The shared
  mapper (`handle_operation` in `sdk/src/odbc/ffi/common.rs`) and the
  `exec_direct`/`execute`/catalog install paths must agree on which statuses
  install payloads. In particular, the `exec_direct` path currently branches on
  `operation.success`; after the change a `SUCCESS_WITH_INFO` reply is a
  successful reply and must not be reported as "The sidecar returned an
  unexpected response to exec_direct" (`HY000`).

Mapping summary:

| Reply status | `success` | Return | Diagnostic | Payload |
|---|---|---|---|---|
| `SUCCESS` | true | `SQL_SUCCESS` | none | install `Result`/`Page` |
| `SUCCESS_WITH_INFO` | true | `SQL_SUCCESS_WITH_INFO` | `sql_state` (default `01000`) + `error_message` | install exactly like `SUCCESS` |
| `NO_DATA` | false | `SQL_NO_DATA` | none | none; executed with no result set |
| `ERROR` | false | `SQL_ERROR` | `sql_state` (default `HY000`) + `error_message` | none |
| `UNSPECIFIED` | any | derived from `success` | as today | as today |

## Conformance cases (this PR)

One line per case; the observable assertions the coder must add:

- `exec_direct_status_no_data` (`test-harness/tests/statement_exec_direct.rs`) — make the mock's `exec_direct` reply carry `status = OPERATION_STATUS_NO_DATA` and `success = false` (suggested knob `MOCK_SIDECAR_STATUS=no-data` supplied through `SidecarConfig::set_env`, or a `MOCK_SIDECAR_MODE` value; the coder chooses); assert `SQLExecDirect` returns `SQL_NO_DATA`, `SQLGetDiagRec(stmt, 1, ...)` returns `SQL_NO_DATA` (no diagnostic record), and `SQLNumResultCols(stmt, ...)` returns `SQL_SUCCESS` with 0 columns (the statement is executed with no result set).
- `exec_direct_status_success_with_info` (`test-harness/tests/statement_exec_direct.rs`) — make the same reply carry `status = OPERATION_STATUS_SUCCESS_WITH_INFO`, `success = true`, `sql_state = "01S02"`, and a modeled `Result`/`Page`; assert `SQLExecDirect` returns `SQL_SUCCESS_WITH_INFO`, `SQLGetDiagRec(stmt, 1, ...)` reports SQLSTATE `01S02`, and `SQLNumResultCols` reports the reply's column count (the payload was installed exactly like `SUCCESS`).
- `operation_response_status_round_trips` (`crates/flex-odbc-proto/tests/wire.rs`) — pin the field-8 bytes for an `OperationResponse` with `status = OPERATION_STATUS_NO_DATA` (tag `0x40`, value `0x03`, `success = false` omitted as a proto3 default), round-trip every status value, decode an old-shape reply encoded with only fields 1-3 as `OPERATION_STATUS_UNSPECIFIED`, and keep the existing `operation_response_result_and_page_bytes_are_pinned` expectation unchanged (an `UNSPECIFIED` status adds no bytes).
- `mock_and_samples_set_operation_status` — set `status` on every `OperationResponse` the mock builds (`operation`, `result_operation`, and `prepared_operation` in `test-harness/src/bin/mock_sidecar.rs`) and on every reply the three sample dispatchers build (`ResponseFactory` in `samples/rust-sample/src/view/response_factory.rs`, `samples/csharp-sample/src/View/ResponseFactory.cs`, and `samples/java-sample/src/main/java/dev/flexconnect/odbc/view/ResponseFactory.java`): `SUCCESS` for success, `ERROR` for failure, and the matching value wherever a backend yields `NO_DATA`/`SUCCESS_WITH_INFO`, so no reply relies on the fallback; the sample unit suites and the cross-implementation tier assert the status on factory output.

## Replay plan

### This PR

- `DriverApi` methods needed: none new. The existing `exec_direct` replay
  mapping is unchanged.
- Replay test location and scenario filter: none for this PR. The two new
  conformance cases live in `test-harness/tests/statement_exec_direct.rs`
  (SDK conformance tier), and the wire case lives in
  `crates/flex-odbc-proto/tests/wire.rs` (proto unit tier).
- Golden replayable set: **unchanged by this PR.** No `ScenarioDefinition` is
  added, no `REQUIRED_SCENARIOS` entry changes, no SQL Server capture runs, and
  no baseline JSON changes. `replayable_scenarios_are_the_expected_set` in
  `test-harness/src/function_baseline_replay.rs` is not edited.
- `PENDING_REPLAY` entries this PR adds or removes: **none.** No
  flex/portable scenario changes outcome.
- Assertions: the conformance cases above; `cargo test -p flex-odbc-proto` and
  `cargo test -p flex-odbc-test-harness -- --test-threads=1` must pass.

### Phase 0 fixture-commit plan (historical record)

As recorded at the Phase 0 fixture commit; where later entrypoints have
landed, the checked-in replay pin and current host code are authoritative.

- `DriverApi` methods needed then:
  - `exec_direct` — the new mapping for capture call `SQLExecDirect`, taking
    the statement handle, the text buffer, and an explicit `TextLength`
    (`SQL_NTS` when the step has no `textLength` arg; a null text pointer when
    `sql` is null). The runner must use the step's `textLength` exactly, not
    recompute it from the string length.
  - Existing mappings already used by these steps: `alloc_handle`,
    `prepare`, `execute`, `disconnect`, `free_handle`, `get_diag_rec`.
- Replay test location: `test-harness/tests/function_baseline_replay.rs`
  (`function_baselines_replay_against_the_mock`), driven through the harness replay
  runner; a focused scenario can be selected through the harness CLI.
- Assertions: `step_matches` (only `return` and `sql_state`, per the step's
  `match` list; setup steps skipped). The replay asserts only the return code
  for `exec_direct_explicit_length`; the conformance FAIL-marker assertion the
  coder added (`test-harness/tests/statement_exec_direct.rs`) proves
  `TextLength` truncation is carried to the sidecar, so this spec does not
  overclaim what the replay asserts.
- Golden replayable set at the fixture commit: unchanged; the
  `replayable_scenarios_are_the_expected_set` pin stayed at 12 names.
- `PENDING_REPLAY` entries at the fixture commit: none. All new flex/portable
  scenarios were auto-pending because the replay runner had no mapping for
  `SQLExecDirect` (and `SQLPrepare` for `exec_direct_after_prepare`).

Per-scenario outcome at the fixture commit:

| Scenario | Classification | Outcome |
|---|---|---|
| `exec_direct_valid_select` | flex / portable | auto-pending: `SQLExecDirect` had no replay mapping. |
| `exec_direct_invalid_sql` | capture-only / server | never replayed (server object error). |
| `exec_direct_before_connect` | flex / portable | auto-pending on `SQLExecDirect`; also needed the D1 disconnect-invalidation gate. |
| `execute_after_exec_direct` | flex / portable | auto-pending on `SQLExecute` (and `SQLExecDirect`). |
| `exec_direct_empty_string` | flex / portable | auto-pending: `SQLExecDirect` had no replay mapping. |
| `exec_direct_null_sql` | flex / dm | not replayed: the Driver Manager screens a null text pointer before the driver. |
| `exec_direct_explicit_length` | flex / portable | auto-pending: `SQLExecDirect` had no replay mapping. |
| `exec_direct_after_prepare` | flex / portable | auto-pending on `SQLPrepare` (and `SQLExecDirect`). |
| `free_handle_stmt_with_open_cursor` | flex / portable | pending on `SQLFetch`; its `exec_direct` step replays once `exec_direct` is mapped. |
| `free_stmt_close_with_open_cursor` | flex / portable | pending on `SQLFetch`/`SQLFreeStmt`; same note. |
| `num_result_cols_after_execute` | flex / portable | pending on `SQLNumResultCols`; same note. |

Fixture-commit totals against the mock: 12 passed, 35 pending, 0 failed.

## Conflicts / pending

These entries are the Phase 0 record; the only one this PR changes is the
`SQL_NO_DATA` / `SQL_SUCCESS_WITH_INFO` item. Where a later task landed, the
checked-in replay pin and current host code are authoritative.

- **D1: `SQLDisconnect` invalidates live statement handles.** In
  `exec_direct_before_connect` the captured `SQLDisconnect` (setup) succeeds
  and the following `SQLExecDirect` returns `SQL_INVALID_HANDLE`; the capture
  heuristic records `origin: "dm"`, but the scenario is deliberately classified
  `portability: "portable"` because the host implements the invalidation so
  direct-FFI callers see it too. The `SQLExecDirect` implementation PR added
  that gate; the scenario's replay outcome is recorded by the checked-in golden
  pin.
- **D8: `SQLExecDirect` has its own request body and is one round trip.**
  `execute_after_exec_direct` captures `SQLExecute` returning `HY010` after a
  successful direct execution; it is pending on `SQLExecute` landing, not on
  `SQLExecDirect`.
- **D9: match portable fields only.** The table asserts only return codes and
  SQLSTATEs. SQL Server message text and native errors are recorded but never
  matched.
- **Null text is Driver-Manager-screened.** `exec_direct_null_sql` captures
  `SQL_ERROR`/`HY009` with the Driver Manager's message. The reference marks
  `HY009` as (DM), so the reference and the capture agree: this is a
  deliberate host adoption (the host returns `HY009` for a null `StatementText`
  as the reference requires, for direct-FFI callers), not a capture conflict.
  Because the Driver Manager screens the call, the scenario never replays.
  The `CaptureDiagnostics` origin heuristic labels it `origin: "driver"` only
  because it infers origin from the SQLSTATE, not the message.
- **`SQL_NO_DATA` and `SQL_SUCCESS_WITH_INFO` are not representable in Phase 0
  — resolved by this PR (wire shape + host mapping).** The reference names both
  outcomes, and the Phase 0 `OperationResponse` could only carry
  success/failure plus one SQLSTATE, so a zero-row searched
  `UPDATE`/`INSERT`/`DELETE` (`SQL_NO_DATA`) or a successful call with an informational
  state (`SQL_SUCCESS_WITH_INFO`, for example `01S02`) could not be expressed.
  This PR adds `OperationStatus status = 8`, the `success` fallback, and the
  mapping in the **Status shape (this PR)** section, and the two conformance
  cases in `test-harness/tests/statement_exec_direct.rs` prove it against the
  mock. The searched-DML **row-count semantics** (the actual affected-row count
  returned by `SQLRowCount`) remain for task `1-sql-row-count-searched-dml`.
  No SQL Server capture was added or changed by this PR.
- **Explicit-length coverage is intentionally narrow.**
  `exec_direct_explicit_length` uses inert trailing content (`-- ignored`) so
  the assertion is about the call carrying the explicit `TextLength`, not about
  SQL parsing. A trailing invalid fragment would discriminate "length honored"
  more sharply but would couple the scenario to server syntax handling.
- **Result-set consumption is a later phase.** `exec_direct_valid_select` stops
  at `SQL_SUCCESS`; the statement is positioned before the first row per the
  reference, and fetching/`SQLRowCount` are covered by Phase 1-2 scenarios.
- **No timeout/cancel test.** Statement requests serialize on the environment
  transport; per-request deadlines and cancellation remain deferred to #1
  (ADR 0002).
