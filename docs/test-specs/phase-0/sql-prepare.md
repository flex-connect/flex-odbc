# SQLPrepare (Phase 0)

This spec covers the ANSI `SQLPrepare` slice. `SQLExecute` is the next, separate
PR; it is captured here only to pin the statement state it consumes. The new
scenarios are captured from `odbc32.dll` (the Driver Manager) against the SQL
Server driver. No flex-odbc implementation exists yet, so every outcome below is
the captured SQL Server / Driver Manager behavior.

## Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlprepare-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlexecute-function?view=sql-server-ver17 (context for the prepared state)
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlexecdirect-function?view=sql-server-ver17 (shared argument and sequence behavior)
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlnumparams-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqldescribeparam-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlnumresultcols-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqldescribecol-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlcolattribute-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlrowcount-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdata-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlclosecursor-function?view=sql-server-ver17

Key reference points used here:

- `StatementText` is the SQL text; `TextLength` is its length in characters.
  A null `StatementText` is `HY009` (DM); `TextLength <= 0` other than
  `SQL_NTS` is `HY090` (DM). The handle must be a valid statement handle.
- `SQLPrepare` returns `SQL_SUCCESS`, `SQL_SUCCESS_WITH_INFO`,
  `SQL_STILL_EXECUTING`, `SQL_ERROR`, or `SQL_INVALID_HANDLE`. It can return
  any SQLSTATE `SQLExecute` can return, depending on when the data source
  evaluates the statement.
- Preparing replaces the statement associated with the handle: the prepared
  statement can be re-executed with `SQLExecute` until it is freed or the handle
  is used in `SQLPrepare`, `SQLExecDirect`, or a catalog function. The reference
  also lists `24000` (invalid cursor state) when a cursor is open on the handle,
  both after `SQLFetch`/`SQLFetchScroll` and before either is called (both
  marked (DM)). A new prepare is therefore not permitted over an open cursor;
  the cursor must be closed first.
- After `SQLPrepare`, the application can request the result-set format:
  `SQLNumResultCols`, `SQLDescribeCol`, and `SQLColAttribute` are valid in the
  prepared state. `SQLNumResultCols` reports the IRD count (0 for a non-query);
  `SQLDescribeCol`/`SQLColAttribute` return `07005` for a prepared non-query
  (except `SQL_DESC_COUNT`), and `HY010` before any prepare/execute.
- Some drivers cannot return syntax or access errors at prepare time; the
  reference tells applications to be ready to handle them at
  `SQLNumResultCols`, `SQLDescribeCol`, `SQLColAttribute`, and `SQLExecute`.
  `SQLRowCount` is `HY010` before `SQLExecute`/`SQLExecDirect`; `SQLGetData`
  is `HY010` when the statement has not executed; `SQLCloseCursor` is `24000`
  when no cursor is open (while `SQLFreeStmt(SQL_CLOSE)` has no effect and
  succeeds).
- Parameter markers (`?`) are allowed in `StatementText`; parameter information
  may be checked at prepare or execute. This fixture captures the marker
  scenarios below; binding and parameter execution are the Phase 3 slice. The
  host enforces the reference's `07002` fewer-bound-than-markers rule locally at
  execute; see "Host-local `07002` rule" below.
- The ANSI entrypoint is implemented; the wide `SQLPrepareW` form is Phase 5.
  The host sends the existing `prepare` request (`connection_id`,
  `statement_id`, `query`) and the sidecar stores the query keyed by
  `(connection_id, statement_id)`; a successful prepare returns
  `OperationResponse.result` for a SELECT so the host installs the IRD.

## Reference digest

Verbatim from the pages listed above. Do not paraphrase.

### SQLPrepare — Returns

SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_STILL_EXECUTING, SQL_ERROR, or SQL_INVALID_HANDLE.

### SQLPrepare — SQLSTATE

The return code associated with each SQLSTATE value is SQL_ERROR, unless noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 01S02 | Option value changed | A specified statement attribute was invalid because of implementation working conditions, so a similar value was temporarily substituted. ... (Function returns SQL_SUCCESS_WITH_INFO.) |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| 21S01 | Insert value list does not match column list | \*StatementText* contained an INSERT statement, and the number of values to be inserted did not match the degree of the derived table. |
| 21S02 | Degree of derived table does not match column list | \*StatementText* contained a CREATE VIEW statement, and the number of names specified is not the same degree as the derived table defined by the query specification. |
| 22018 | Invalid character value for cast specification | \*StatementText* contained a SQL statement that contained a literal or parameter, and the value was incompatible with the data type of the associated table column. |
| 22019 | Invalid escape character | The argument StatementText contained a LIKE predicate with an ESCAPE in the WHERE clause, and the length of the escape character following ESCAPE was not equal to 1. |
| 22025 | Invalid escape sequence | The argument StatementText contained "LIKE*pattern value*ESCAPE*escape character*" in the WHERE clause, and the character following the escape character in the pattern value was neither "%" nor "_". |
| 24000 | Invalid cursor state | (DM) A cursor was open on the StatementHandle, and SQLFetch or SQLFetchScroll had been called. A cursor was open on the StatementHandle, but SQLFetch or SQLFetchScroll had not been called. |
| 34000 | Invalid cursor name | \*StatementText* contained a positioned DELETE or a positioned UPDATE, and the cursor referenced by the statement being prepared was not open. |
| 3D000 | Invalid catalog name | The catalog name specified in StatementText was invalid. |
| 3F000 | Invalid schema name | The schema name specified in StatementText was invalid. |
| 42000 | Syntax error or access violation | \*StatementText* contained a SQL statement that was not preparable or contained a syntax error. \*StatementText* contained a statement for which the user did not have the required privileges. |
| 42S01 | Base table or view already exists | \*StatementText* contained a CREATE TABLE or CREATE VIEW statement, and the table name or view name specified already exists. |
| 42S02 | Base table or view not found | \*StatementText* contained a DROP TABLE or a DROP VIEW statement, and the specified table name or view name did not exist. ... |
| 42S11 | Index already exists | \*StatementText* contained a CREATE INDEX statement, and the specified index name already existed. |
| 42S12 | Index not found | \*StatementText* contained a DROP INDEX statement, and the specified index name did not exist. |
| 42S21 | Column already exists | \*StatementText* contained an ALTER TABLE statement, and the column specified in the ADD clause is not unique or identifies an existing column in the base table. |
| 42S22 | Column not found | \*StatementText* contained a CREATE INDEX statement, and one or more of the column names specified in the column list did not exist. ... |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. ... |
| HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
| HY008 | Operation canceled | Asynchronous processing was enabled for the StatementHandle. ... |
| HY009 | Invalid use of null pointer | (DM) \*StatementText* was a null pointer. |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for the connection handle that is associated with the StatementHandle. ... |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY090 | Invalid string or buffer length | (DM) The argument TextLength was less than or equal to 0 but not equal to SQL_NTS. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see SQLEndTran Function. |
| HYC00 | Optional feature not implemented | The concurrency setting was invalid for the type of cursor defined. ... |
| HYT00 | Timeout expired | The timeout period expired before the data source returned the result set. ... |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. ... |
| IM001 | Driver does not support this function | (DM) The driver associated with the StatementHandle does not support the function. |
| IM017 | Polling is disabled in asynchronous notification mode | Whenever the notification model is used, polling is disabled. |
| IM018 | *SQLCompleteAsync* has not been called to complete the previous asynchronous operation on this handle. | If the previous function call on the handle returns SQL_STILL_EXECUTING and if notification mode is enabled, SQLCompleteAsync must be called on the handle to do post-processing and complete the operation. |

### SQLPrepare — argument rules

- "The application calls **SQLPrepare** to send a SQL statement to the data source for preparation."
- "The application can include one or more parameter markers in the SQL statement. To include a parameter marker, the application embeds a question mark (?) into the SQL string at the appropriate position."
- "Depending on the capabilities of the driver and data source, parameter information (such as data types) might be checked when the statement is prepared (if all parameters have been bound) or when it is executed (if all parameters have not been bound). For maximum interoperability, an application should unbind all parameters that applied to an old SQL statement before preparing a new SQL statement on the same statement. This prevents errors that are due to old parameter information being applied to the new statement."
- "After a statement is prepared, the application uses the statement handle to refer to the statement in later function calls. The prepared statement associated with the statement handle can be re-executed by calling **SQLExecute** until the application frees the statement ... or until the statement handle is used in a call to **SQLPrepare**, **SQLExecDirect**, or one of the catalog functions."
- "Some drivers cannot return syntax errors or access violations when the application calls **SQLPrepare**. ... an application must be able to handle these conditions when calling subsequent related functions such as **SQLNumResultCols**, **SQLDescribeCol**, **SQLColAttribute**, and **SQLExecute**."
- *StatementText* is the SQL text string; *TextLength* is its length in characters. A null *StatementText* is `HY009` (DM); `TextLength <= 0` other than `SQL_NTS` is `HY090` (DM).

### SQLExecDirect — Returns

SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_NEED_DATA, SQL_STILL_EXECUTING, SQL_ERROR, SQL_NO_DATA, SQL_INVALID_HANDLE, or SQL_PARAM_DATA_AVAILABLE.

### SQLExecDirect — SQLSTATE rows bearing on parameter markers

The return code associated with each SQLSTATE value is SQL_ERROR, unless noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 07002 | COUNT field incorrect | The number of parameters specified in **SQLBindParameter** was less than the number of parameters in the SQL statement contained in \*StatementText*. **SQLBindParameter** was called with *ParameterValuePtr* set to a null pointer, *StrLen_or_IndPtr* not set to SQL_NULL_DATA or SQL_DATA_AT_EXEC, and *InputOutputType* not set to SQL_PARAM_OUTPUT, so that the number of parameters specified in **SQLBindParameter** was greater than the number of parameters in the SQL statement contained in \*StatementText*. |
| HY009 | Invalid use of null pointer | (DM) \*StatementText* was a null pointer. |
| HY090 | Invalid string or buffer length | (DM) The argument TextLength was less than or equal to 0 but not equal to SQL_NTS. ... |

### SQLExecDirect — argument rules

- "You can include one or more parameter markers in the SQL statement. To include a parameter marker, embed a question mark (?) into the SQL statement at the appropriate position."
- "After a successful call to **SQLExecDirect** that returns a result set (such as from a SELECT statement), the statement handle is positioned before the first row of the result set."
- "If **SQLExecDirect** executes a searched update, insert, or delete statement that doesn't affect any rows at the data source, the call to **SQLExecDirect** returns SQL_NO_DATA."
- "If **SQLExecDirect** encounters a data-at-execution parameter, it returns SQL_NEED_DATA. Send the data using **SQLParamData** and **SQLPutData**."

### SQLNumParams — Returns

SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_STILL_EXECUTING, SQL_ERROR, or SQL_INVALID_HANDLE.

### SQLNumParams — SQLSTATE

The return code associated with each SQLSTATE value is SQL_ERROR, unless noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. ... |
| HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
| HY008 | Operation canceled | Asynchronous processing was enabled for the StatementHandle. ... |
| HY010 | Function sequence error | (DM) The function was called prior to calling **SQLPrepare** or **SQLExecDirect** for the *StatementHandle*. ... |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) ... |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. ... |
| IM001 | Driver does not support this function | (DM) The driver associated with the StatementHandle does not support the function. |
| IM017 | Polling is disabled in asynchronous notification mode | Whenever the notification model is used, polling is disabled. |
| IM018 | *SQLCompleteAsync* has not been called to complete the previous asynchronous operation on this handle. | ... |

### SQLNumParams — argument rules

- "**SQLNumParams** can be called only after **SQLPrepare** has been called."
- "If the statement associated with *StatementHandle* does not contain parameters, **SQLNumParams** sets \**ParameterCountPtr* to 0."
- "The number of parameters returned by **SQLNumParams** is the same value as the SQL_DESC_COUNT field of the IPD."

### SQLDescribeParam — Returns

SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_STILL_EXECUTING, SQL_ERROR, or SQL_INVALID_HANDLE.

### SQLDescribeParam — SQLSTATE

The return code associated with each SQLSTATE value is SQL_ERROR, unless noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 07009 | Invalid descriptor index | (DM) The value specified for the argument *ParameterNumber* is less than 1. The value specified for the argument *ParameterNumber* was greater than the number of parameters in the associated SQL statement. The parameter marker was part of a non-DML statement. The parameter marker was part of a SELECT list. |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| 21S01 | Insert value list does not match column list | The number of parameters in the INSERT statement did not match the number of columns in the table named in the statement. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. ... |
| HY001 | Memory allocation error | The driver was unable to allocate memory that is required to support execution or completion of the function. |
| HY008 | Operation canceled | Asynchronous processing was enabled for the StatementHandle. ... |
| HY010 | Function sequence error | (DM) The function was called before calling **SQLPrepare** or **SQLExecDirect** for the *StatementHandle*. ... |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) ... |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. ... |
| IM001 | Driver does not support this function | (DM) The driver associated with the StatementHandle does not support the function. |
| IM017 | Polling is disabled in asynchronous notification mode | Whenever the notification model is used, polling is disabled. |
| IM018 | *SQLCompleteAsync* has not been called to complete the previous asynchronous operation on this handle. | ... |

### SQLDescribeParam — argument rules

- *ParameterNumber* is "ordered sequentially in increasing parameter order, starting at 1." "Parameter markers are numbered in increasing parameter order, starting with 1, in the order they appear in the SQL statement."
- *DataTypePtr* "is read from the SQL_DESC_CONCISE_TYPE record field of the IPD."
- *ParameterSizePtr* returns "the size, in characters, of the column or expression of the corresponding parameter marker as defined by the data source."
- *DecimalDigitsPtr* returns "the number of decimal digits of the column or expression of the corresponding parameter as defined by the data source."
- *NullablePtr* "is read from the SQL_DESC_NULLABLE field of the IPD": `SQL_NO_NULLS` (default), `SQL_NULLABLE`, or `SQL_NULLABLE_UNKNOWN`.

## Scenarios

Existing (kept; used by this spec):

- `invalid_handle_prepare` (flex / dm) — `SQLPrepare(NULL, "select 1")` is
  `SQL_INVALID_HANDLE`, screened by the Driver Manager.
- `prepare_on_disconnected_connection` (flex / portable) — `SQLDisconnect`
  invalidates the live statement (D1), so a later `SQLPrepare` is
  `SQL_INVALID_HANDLE`.
- `prepare_execute_valid_select` (flex / portable) — prepare then
  `SQLExecute` succeeds.
- `prepare_empty_string` (flex / portable) — a non-null, zero-length
  `StatementText` (`SQL_NTS`) prepares successfully.
- `prepare_null_string` (flex / portable) — a null `StatementText` pointer is
  `SQL_ERROR`/`HY009`.
- `prepare_invalid_sql` (capture-only / server) — preparing an unknown table
  succeeds; SQL Server defers the object error.
- `execute_prepared_invalid_sql` (capture-only / server) — the deferred error
  surfaces as `SQL_ERROR`/`42S02` at `SQLExecute`.
- `execute_before_prepare` (flex / portable) — `SQLExecute` with no prepare is
  `SQL_ERROR`/`HY010`.
- `execute_after_exec_direct` (flex / portable) — `SQLExecute` after a direct
  execution is `SQL_ERROR`/`HY010` (the handle is not prepared).
- `double_execute_after_prepare` (flex / portable) — a second `SQLExecute` of a
  SELECT without closing its cursor is `SQL_ERROR`/`24000`.
- `exec_direct_after_prepare` (flex / portable) — `SQLExecDirect` after a
  prepare succeeds.
- `fetch_before_execute` (flex / portable) — `SQLFetch` after prepare but
  before execute is `SQL_ERROR`/`HY010`.
- `disconnect_with_live_statement` (flex / portable) — after disconnect, the
  prepared statement's `SQLExecute` is `SQL_INVALID_HANDLE`.

Added by this fixture commit (`Scenarios.Prepare`, appended to `Catalog.All`
after `Scenarios.Info`, so the catalog order is insertion-only):

- `prepare_after_exec_direct` (flex / dm) — execute a SELECT directly, then
  prepare another SELECT. The capture is `SQL_ERROR`/`24000`: the unfetched
  direct cursor is still open, so the direct statement is **not** replaced.
  This corrects the plan's expectation that the prepare would replace it; the
  reference's "cursor open, fetch not called" rule applies.
- `prepare_twice` (flex / portable) — two different statements can be prepared
  in sequence on one handle; both succeed.
- `prepare_after_open_cursor` (flex / dm) — prepare + execute + fetch, then
  prepare another statement: `SQL_ERROR`/`24000` (cursor open and fetched).
- `prepare_after_open_cursor_no_fetch` (flex / dm) — prepare + execute, then
  prepare another statement without fetching: `SQL_ERROR`/`24000` (cursor open
  and not fetched).
- `prepare_after_close_cursor` (flex / portable) — execute directly, close the
  cursor, then prepare: succeeds, showing the close returns the statement to a
  preparable state.
- `prepare_explicit_length` (flex / portable) — `TextLength` 8 over
  `SELECT 1 -- ignored`; the call succeeds and the `preparedText` prefix
  documents the length-covered text.
- `prepare_negative_length` (flex / dm) — `TextLength` -5 is
  `SQL_ERROR`/`HY090` from the Driver Manager.
- `prepare_null_handle` (flex / dm) — `SQLPrepare(NULL, ...)` is
  `SQL_INVALID_HANDLE`. The older `invalid_handle_prepare` covers the same
  behavior; this scenario records the handle it passed explicitly as `"null"`.
- `num_result_cols_after_prepare` (flex / portable) — `SQLNumResultCols` in
  the prepared state reports the IRD count 2.
- `num_result_cols_after_prepare_non_query` (flex / portable) — a prepared
  `set nocount on` reports 0 columns.
- `describe_col_after_prepare` (flex / portable) — `SQLDescribeCol` reads the
  prepared IRD: column 2 is `name`, `SQL_WVARCHAR`, size 64, not nullable.
- `col_attribute_after_prepare` (flex / portable) — `SQLColAttribute` reads the
  prepared IRD: `SQL_DESC_CONCISE_TYPE` 4, `SQL_DESC_NAME` `"name"`, and
  `SQL_DESC_COUNT` 2.
- `row_count_after_prepare` (flex / portable) — `SQLRowCount` prepared but not
  executed is `SQL_ERROR`/`HY010`: there is no executed count.
- `get_data_after_prepare` (flex / portable) — `SQLGetData` prepared but not
  executed is `SQL_ERROR`/`HY010`: the statement is not in an executed state
  (not 24000; there is no cursor at all).
- `close_cursor_after_prepare` (flex / portable) — `SQLCloseCursor` in the
  prepared state is `SQL_ERROR`/`24000`: prepare opens no cursor.
- `free_stmt_close_after_prepare` (flex / portable) — `SQLFreeStmt(SQL_CLOSE)`
  after prepare succeeds and has no effect. A following `SQLExecute` stays
  pending on the SQLExecute PR, so the scenario asserts only the close.

Parameter-marker capture (this fixture commit). SQL Server, through
`odbc32.dll`, answers `SQLNumParams`/`SQLDescribeParam` for the prepared state:

- `prepare_one_parameter_marker` (flex / portable) — one marker
  (`customer_id = ?`): `SQLNumParams` reports 1 and `SQLDescribeParam(1)`
  succeeds with a record.
- `prepare_many_parameter_markers` (flex / portable) — three markers across
  integer, character, and bit comparisons: the count is 3 and parameters 1 and
  3 are describable.
- `prepare_marker_in_string_literal` (flex / portable) — the `?` in
  `name = '?'` is literal text: the count is 0 and `SQLDescribeParam(1)` is
  `07009`.
- `prepare_marker_in_quoted_identifiers` (flex / portable) — `?` inside a
  double-quoted identifier (`"id?column"` and `"name?column"`) is identifier
  text: the count is 0, `07009`. Captured SQL is ANSI/ODBC; the 2026-12-31
  re-capture records `"name?column"`, not SQL Server's `[name?column]`.
- `prepare_marker_in_line_comment` (flex / portable) — `?` inside `-- ?` is
  comment text: the count is 0, `07009`.
- `prepare_marker_in_block_comment` (flex / portable) — `?` inside `/* ? */` is
  comment text: the count is 0, `07009`.
- `exec_direct_unbound_parameter_marker` (flex / portable) — `SQLExecDirect` of
  a one-marker statement with nothing bound is `SQL_ERROR`/`07002`; the host
  now produces it locally with no request, and a following `SQLNumParams` is
  `SQL_ERROR`/`HY010`.

## Expected outcomes

From `test-data/expected/function-baselines.json`. Only the scenario's own
assert steps are asserted; setup steps are skipped by the matcher
(`role: "setup"`).

New scenarios:

| Scenario | Step | Call | Return | SQLSTATE | Match |
|---|---|---|---|---|---|
| `prepare_after_exec_direct` | `exec_direct` | `SQLExecDirect(stmt, select customers)` | `SQL_SUCCESS` | — | return |
| `prepare_after_exec_direct` | `prepare` | `SQLPrepare(stmt, select customer ids)` | `SQL_ERROR` | `24000` | return, sql_state |
| `prepare_twice` | `prepare` | `SQLPrepare(stmt, select customer ids)` | `SQL_SUCCESS` | — | return |
| `prepare_twice` | `prepare_2` | `SQLPrepare(stmt, select customers)` | `SQL_SUCCESS` | — | return, sql_state |
| `prepare_after_open_cursor` | `prepare` | `SQLPrepare(stmt, select customers)` | `SQL_SUCCESS` | — | return |
| `prepare_after_open_cursor` | `execute` | `SQLExecute(stmt)` | `SQL_SUCCESS` | — | return, sql_state |
| `prepare_after_open_cursor` | `fetch` | `SQLFetch(stmt)` | `SQL_SUCCESS` | — | return |
| `prepare_after_open_cursor` | `prepare_2` | `SQLPrepare(stmt, select customer ids)` | `SQL_ERROR` | `24000` | return, sql_state |
| `prepare_after_open_cursor_no_fetch` | `prepare` | `SQLPrepare(stmt, select customers)` | `SQL_SUCCESS` | — | return |
| `prepare_after_open_cursor_no_fetch` | `execute` | `SQLExecute(stmt)` | `SQL_SUCCESS` | — | return, sql_state |
| `prepare_after_open_cursor_no_fetch` | `prepare_2` | `SQLPrepare(stmt, select customer ids)` | `SQL_ERROR` | `24000` | return, sql_state |
| `prepare_after_close_cursor` | `exec_direct` | `SQLExecDirect(stmt, select customers)` | `SQL_SUCCESS` | — | return |
| `prepare_after_close_cursor` | `close_cursor` | `SQLCloseCursor(stmt)` | `SQL_SUCCESS` | — | return, sql_state |
| `prepare_after_close_cursor` | `prepare` | `SQLPrepare(stmt, select customer ids)` | `SQL_SUCCESS` | — | return, sql_state |
| `prepare_explicit_length` | `prepare` | `SQLPrepare(stmt, "SELECT 1 -- ignored", TextLength = 8)` | `SQL_SUCCESS` | — | return |
| `prepare_negative_length` | `prepare` | `SQLPrepare(stmt, "SELECT 1", TextLength = -5)` | `SQL_ERROR` | `HY090` | return, sql_state |
| `prepare_null_handle` | `prepare` | `SQLPrepare(NULL, "select 1")` | `SQL_INVALID_HANDLE` | — | return |
| `num_result_cols_after_prepare` | `prepare` | `SQLPrepare(stmt, select customers)` | `SQL_SUCCESS` | — | return |
| `num_result_cols_after_prepare` | `num_result_cols` | `SQLNumResultCols(stmt)` | `SQL_SUCCESS` | — | return, result (`columnCount` 2) |
| `num_result_cols_after_prepare_non_query` | `prepare` | `SQLPrepare(stmt, "set nocount on")` | `SQL_SUCCESS` | — | return |
| `num_result_cols_after_prepare_non_query` | `num_result_cols` | `SQLNumResultCols(stmt)` | `SQL_SUCCESS` | — | return, result (`columnCount` 0) |
| `describe_col_after_prepare` | `prepare` | `SQLPrepare(stmt, select customers)` | `SQL_SUCCESS` | — | return |
| `describe_col_after_prepare` | `describe_col` | `SQLDescribeCol(stmt, 2)` | `SQL_SUCCESS` | — | return, result |
| `col_attribute_after_prepare` | `prepare` | `SQLPrepare(stmt, select customers)` | `SQL_SUCCESS` | — | return |
| `col_attribute_after_prepare` | `col_attribute` | `SQLColAttribute(stmt, 1, SQL_DESC_CONCISE_TYPE)` | `SQL_SUCCESS` | — | return, result (4) |
| `col_attribute_after_prepare` | `col_attribute_2` | `SQLColAttribute(stmt, 2, SQL_DESC_NAME)` | `SQL_SUCCESS` | — | return, result (`"name"`) |
| `col_attribute_after_prepare` | `col_attribute_3` | `SQLColAttribute(stmt, 1, SQL_DESC_COUNT)` | `SQL_SUCCESS` | — | return, result (2) |
| `row_count_after_prepare` | `prepare` | `SQLPrepare(stmt, select customers)` | `SQL_SUCCESS` | — | return |
| `row_count_after_prepare` | `row_count` | `SQLRowCount(stmt)` | `SQL_ERROR` | `HY010` | return, sql_state |
| `get_data_after_prepare` | `prepare` | `SQLPrepare(stmt, select customers)` | `SQL_SUCCESS` | — | return |
| `get_data_after_prepare` | `get_data` | `SQLGetData(stmt, 1, SQL_C_CHAR, 64)` | `SQL_ERROR` | `HY010` | return, sql_state |
| `close_cursor_after_prepare` | `prepare` | `SQLPrepare(stmt, select customers)` | `SQL_SUCCESS` | — | return |
| `close_cursor_after_prepare` | `close_cursor` | `SQLCloseCursor(stmt)` | `SQL_ERROR` | `24000` | return, sql_state |
| `free_stmt_close_after_prepare` | `prepare` | `SQLPrepare(stmt, select customers)` | `SQL_SUCCESS` | — | return |
| `free_stmt_close_after_prepare` | `free_stmt_SQL_CLOSE` | `SQLFreeStmt(stmt, SQL_CLOSE)` | `SQL_SUCCESS` | — | return |

Parameter-marker scenarios (this fixture commit):

| Scenario | Step | Call | Return | SQLSTATE | Match |
|---|---|---|---|---|---|
| `prepare_one_parameter_marker` | `prepare` | `SQLPrepare(stmt, customer_id = ?)` | `SQL_SUCCESS` | — | return |
| `prepare_one_parameter_marker` | `num_params` | `SQLNumParams(stmt)` | `SQL_SUCCESS` | — | return, result (`parameterCount` 1) |
| `prepare_one_parameter_marker` | `describe_param` | `SQLDescribeParam(stmt, 1)` | `SQL_SUCCESS` | — | return |
| `prepare_many_parameter_markers` | `prepare` | `SQLPrepare(stmt, customer_id = ? and name = ? and active = ?)` | `SQL_SUCCESS` | — | return |
| `prepare_many_parameter_markers` | `num_params` | `SQLNumParams(stmt)` | `SQL_SUCCESS` | — | return, result (`parameterCount` 3) |
| `prepare_many_parameter_markers` | `describe_param` | `SQLDescribeParam(stmt, 1)` | `SQL_SUCCESS` | — | return |
| `prepare_many_parameter_markers` | `describe_param_2` | `SQLDescribeParam(stmt, 3)` | `SQL_SUCCESS` | — | return |
| `prepare_marker_in_string_literal` | `prepare` | `SQLPrepare(stmt, name = '?')` | `SQL_SUCCESS` | — | return |
| `prepare_marker_in_string_literal` | `num_params` | `SQLNumParams(stmt)` | `SQL_SUCCESS` | — | return, result (`parameterCount` 0) |
| `prepare_marker_in_string_literal` | `describe_param` | `SQLDescribeParam(stmt, 1)` | `SQL_ERROR` | `07009` | return, sql_state |
| `prepare_marker_in_quoted_identifiers` | `prepare` | `SQLPrepare(stmt, "id?column" / "name?column")` | `SQL_SUCCESS` | — | return |
| `prepare_marker_in_quoted_identifiers` | `num_params` | `SQLNumParams(stmt)` | `SQL_SUCCESS` | — | return, result (`parameterCount` 0) |
| `prepare_marker_in_quoted_identifiers` | `describe_param` | `SQLDescribeParam(stmt, 1)` | `SQL_ERROR` | `07009` | return, sql_state |
| `prepare_marker_in_line_comment` | `prepare` | `SQLPrepare(stmt, select ... -- ?)` | `SQL_SUCCESS` | — | return |
| `prepare_marker_in_line_comment` | `num_params` | `SQLNumParams(stmt)` | `SQL_SUCCESS` | — | return, result (`parameterCount` 0) |
| `prepare_marker_in_line_comment` | `describe_param` | `SQLDescribeParam(stmt, 1)` | `SQL_ERROR` | `07009` | return, sql_state |
| `prepare_marker_in_block_comment` | `prepare` | `SQLPrepare(stmt, select ... /* ? */)` | `SQL_SUCCESS` | — | return |
| `prepare_marker_in_block_comment` | `num_params` | `SQLNumParams(stmt)` | `SQL_SUCCESS` | — | return, result (`parameterCount` 0) |
| `prepare_marker_in_block_comment` | `describe_param` | `SQLDescribeParam(stmt, 1)` | `SQL_ERROR` | `07009` | return, sql_state |
| `exec_direct_unbound_parameter_marker` | `exec_direct` | `SQLExecDirect(stmt, customer_id = ?)` with nothing bound | `SQL_ERROR` | `07002` | return, sql_state |
| `exec_direct_unbound_parameter_marker` | `num_params` | `SQLNumParams(stmt)` after the failed direct execute | `SQL_ERROR` | `HY010` | return, sql_state |

Captured detail for the new scenarios:

- `prepare_after_exec_direct`, `prepare_after_open_cursor`, and
  `prepare_after_open_cursor_no_fetch` all capture `24000`. The after-fetch case
  is screened by the Driver Manager (`[Microsoft][ODBC Driver Manager] Invalid
  cursor state`); the two unfetched cases return the SQL Server driver's
  `[Microsoft][ODBC SQL Server Driver]Invalid cursor state`. The
  `CaptureDiagnostics` origin heuristic labels all three `origin: "driver"`
  because it infers origin from the SQLSTATE/message.
- `prepare_negative_length` and the `prepare_null_handle`/`invalid_handle_prepare`
  paths are Driver-Manager-screened; `prepare_null_string` records `HY009` with
  the Driver Manager's `Invalid argument value` message.
- `prepare_explicit_length` records
  `{handle: "stmt", sql: "SELECT 1 -- ignored", textLength: 8, preparedText:
  "SELECT 1"}`. The trailing comment is inert, so the captured success does not
  by itself prove the length was honored; the host-only/conformance assertion
  must check the sidecar received only the prefix.
- `get_data_after_prepare` records `{indicator: 0, text: ""}` because the
  capture tool reads its buffer even on an error; the step matches only
  `return`/`sql_state`, so the undefined buffer is not pinned.
- The `describe_col_after_prepare` result is
  `{name: "name", dataType: "SQL_WVARCHAR", dataTypeCode: -9, columnSize: 64,
  decimalDigits: 0, nullable: 0}`, matching the executed-state
  `describe_col_name` capture.
- `col_attribute_after_prepare` results are
  `{value: 4}` for `SQL_DESC_CONCISE_TYPE`, `{text: "name", stringLength: 4}`
  for `SQL_DESC_NAME`, and `{value: 2}` for `SQL_DESC_COUNT`, matching the
  executed-state captures.
- `prepare_one_parameter_marker` records
  `{dataType: "SQL_INTEGER", dataTypeCode: 4, parameterSize: 10,
  decimalDigits: 0, nullable: 0}` for parameter 1. `nullable` 0 is
  `SQL_NO_NULLS`. The values are data-source-defined (the reference reads them
  from the IPD), so the step matches only `return`.
- `prepare_many_parameter_markers` records parameter 1 as `SQL_INTEGER`,
  size 10, digits 0, `SQL_NO_NULLS`, and parameter 3 (`active = ?`) as
  `SQL_BIT`, size 1, digits 0, `SQL_NO_NULLS`. Parameter 2 (`name = ?`) is not
  described; the scenario proves the first and last markers are describable.
- `prepare_marker_in_string_literal`, `prepare_marker_in_line_comment`, and
  `prepare_marker_in_block_comment` capture `parameterCount` 0 and a driver
  `SQLDescribeParam` `SQL_ERROR`/`07009`
  (`[Microsoft][ODBC SQL Server Driver]Invalid parameter number`, the legacy
  driver text). `prepare_marker_in_quoted_identifiers` captures the same return
  and SQLSTATE with the re-captured Driver 18 message
  (`[Microsoft][ODBC Driver 18 for SQL Server]Invalid parameter number`). The
  step args record the exact SQL text, so the capture pins what SQL Server
  treats as a marker. `prepare_marker_in_quoted_identifiers` was re-captured on
  2026-12-31 with the ANSI SQL
  `select customer_id as "id?column", name as "name?column" from customers where customer_id = 1`;
  `prepare` is `SQL_SUCCESS`, `num_params` reports `parameterCount` 0, and
  `describe_param` is `SQL_ERROR`/`07009`.
- `exec_direct_unbound_parameter_marker` captures the driver's
  `SQL_ERROR`/`07002` (`COUNT field incorrect or syntax error`) for a directly
  executed marker with nothing bound. The following `SQLNumParams` is
  `SQL_ERROR`/`HY010`; its diagnostic text is the Driver Manager's
  `[Microsoft][ODBC Driver Manager] Function sequence error`, though the
  `CaptureDiagnostics` origin heuristic labels it `driver`.

Existing scenarios (unchanged captures):

| Scenario | Step | Call | Return | SQLSTATE | Match |
|---|---|---|---|---|---|
| `invalid_handle_prepare` | `prepare` | `SQLPrepare(NULL, "select 1")` | `SQL_INVALID_HANDLE` | — | return |
| `prepare_on_disconnected_connection` | `prepare` | `SQLPrepare(stmt, ...)` after disconnect | `SQL_INVALID_HANDLE` | — | return |
| `prepare_execute_valid_select` | `prepare` / `execute` | `SQLPrepare`, `SQLExecute` | `SQL_SUCCESS` / `SQL_SUCCESS` | — | return |
| `prepare_empty_string` | `prepare` | `SQLPrepare(stmt, "")` | `SQL_SUCCESS` | — | return, sql_state |
| `prepare_null_string` | `prepare` | `SQLPrepare(stmt, NULL)` | `SQL_ERROR` | `HY009` | return, sql_state |
| `prepare_invalid_sql` | `prepare` | `SQLPrepare(stmt, select missing_table)` | `SQL_SUCCESS` | — | return |
| `execute_prepared_invalid_sql` | `execute` | `SQLExecute(stmt)` | `SQL_ERROR` | `42S02` | return, sql_state |
| `execute_before_prepare` | `execute` | `SQLExecute(stmt)` | `SQL_ERROR` | `HY010` | return, sql_state |
| `execute_after_exec_direct` | `execute` | `SQLExecute(stmt)` | `SQL_ERROR` | `HY010` | return, sql_state |
| `double_execute_after_prepare` | `execute_2` | second `SQLExecute(stmt)` | `SQL_ERROR` | `24000` | return, sql_state |
| `exec_direct_after_prepare` | `prepare` / `exec_direct` | `SQLPrepare`, `SQLExecDirect` | `SQL_SUCCESS` / `SQL_SUCCESS` | — | return |
| `fetch_before_execute` | `fetch` | `SQLFetch(stmt)` after prepare | `SQL_ERROR` | `HY010` | return |
| `disconnect_with_live_statement` | `execute` | `SQLExecute(stmt)` after disconnect | `SQL_INVALID_HANDLE` | — | return, sql_state |

The setup `connect` step in every scenario returns `SQL_SUCCESS_WITH_INFO` with
the SQL Server `01000` informational records; it is `role: "setup"` and matched
only on `return`. No SQL Server message text or native error is asserted.

## Deferred closeout rules

These two rules close the 2026-12-02 deferred items recorded for this spec.
Neither adds a capture, `ScenarioDefinition`, `REQUIRED_SCENARIOS` entry,
baseline change, golden-list entry, or `PENDING_REPLAY` entry.

### Host-local `07002` rule (DEF-2026-12-02-parameter-markers-are-captured-bind-exec)

The SQLExecDirect and SQLExecute references return `07002` when the number of
parameters specified in `SQLBindParameter` is less than the number of markers
in the SQL statement. The host enforces that direction locally, before any
round trip, on `SQLExecDirect`/`SQLExecDirectW` and `SQLExecute`, including the
parameter-array path:

- **Marker count.** Count `?` markers in the normalized query with the same
  scan `SQLNumParams` uses; string literals, double-quoted identifiers, and
  `--` / `/* */` comments are skipped (`[` is ordinary text).
- **Bound count.** The number of distinct APD parameter numbers, counting every
  kind — input, input/output, output-only, and data-at-execution bindings. An
  output-only binding occupies a marker position, as in the captured
  `{call usp_parameter_echo(?, ?)}` procedure.
- **Fewer bound than markers.** `SQL_ERROR`/`07002`, no request sent, and the
  statement execution state unchanged (no executed state installed, no
  `SQL_NEED_DATA` entered). For a parameter array the processed count is
  written as 0 and no status entries are written (a pre-execution error).
- **Data-at-execution.** A DAE binding counts as bound: 1 marker + 1 DAE
  binding still returns `SQL_NEED_DATA`; 2 markers + 1 DAE binding is `07002`
  before the DAE sequence starts.
- **Output-only on a marker-free query.** An output-only binding on a query
  with no markers (the existing output write-back test) still succeeds; the
  reference's `07002` "greater than" clause excludes `SQL_PARAM_OUTPUT`.
- **Sidecar-owned remainder.** The host does **not** implement the
  greater-than direction, parameter numbering/order alignment, or contiguity
  checks; those stay sidecar-owned (the mock and the Java sample keep their
  existing checks), as does the array per-parameter-number mismatch. The
  existing sidecar checks are not dropped.

Direct SDK tests that must stay or land (the coder implements them; this
fixture adds none):

- host-local `07002` for `SQLExecDirect` with fewer bindings than markers, with
  the mock request log proving no request was sent;
- `SQLExecute` on a prepared marker statement with fewer bindings, with no
  execute request;
- a data-at-execution binding counted as bound (1 marker → `SQL_NEED_DATA`,
  2 markers → `07002`);
- an output-only binding with no markers still succeeds;
- an output-only binding aligned to a marker in
  `{call usp_parameter_echo(?, ?)}` succeeds;
- a `?` inside a literal or comment does not trigger `07002`;
- the existing parameter-array `07002` tests (processed count 0, no status
  entries, no request).

The existing `the_mock_rejects_a_marker_count_mismatch` test in
`test-harness/tests/statement_parameter_execution.rs` now hits the host-local
path for its fewer-than cases; the mock's own `07002` remains reachable only
for the ordering/greater-than cases (and the array per-parameter-number
mismatch).

### Accepted sidecar-deferred prepare validation (DEF-2026-12-02-server-side-prepare-validation-is-deferr)

Server-side prepare validation is accepted sidecar-deferred behavior, not an
open host gap. `SQLPrepare` stores the query and installs the sidecar's result
metadata with no host prepare-time validation; `SQLExecute` surfaces the
sidecar's deferred `42S02`/`42000` error. `prepare_invalid_sql` and
`execute_prepared_invalid_sql` stay capture-only/server, and no host test
fabricates a prepare-time error.

## Replay plan

- Current state: `SQLPrepare` and `SQLExecute` are both in `SUPPORTED_CALLS`
  (`test-harness/src/function_baseline_replay.rs`) with their `DriverApi`
  mappings. The prepared-only scenarios (`prepare_twice`,
  `prepare_after_close_cursor`, `prepare_explicit_length`,
  `num_result_cols_after_prepare`, `num_result_cols_after_prepare_non_query`,
  `describe_col_after_prepare`, `col_attribute_after_prepare`,
  `row_count_after_prepare`, `get_data_after_prepare`,
  `close_cursor_after_prepare`, `free_stmt_close_after_prepare`) and the
  execute scenarios (`prepare_execute_valid_select`, `execute_before_prepare`,
  `execute_after_exec_direct`, `double_execute_after_prepare`,
  `disconnect_with_live_statement`) replay green and are in the golden
  `replayable_scenarios_are_the_expected_set` list.
- Replay test location: `test-harness/tests/function_baseline_replay.rs`
  (`function_baselines_replay_against_the_mock`), driven through the harness
  replay runner. Classification and the golden set live in
  `test-harness/src/function_baseline_replay.rs`.
- Assertions: `step_matches` (only the fields in each step's `match` list;
  setup steps skipped).
- `PENDING_REPLAY` entries this spec adds or removes: **none**. `SQLPrepare`
  and `SQLExecute` are mapped, the mock sidecar prepares and returns the
  catalog's result metadata, and the host installs the IRD from the `prepare`
  reply, so the prepared and execute scenarios replay. The four existing entries
  (`set_env_attr_invalid_attribute`, `connect_empty_connection_string`,
  `diag_rec_iteration`, `get_data_null_repeated`) stay.

The flex/dm scenarios never replay: the 24000 cursor-state paths
(`prepare_after_exec_direct`, `prepare_after_open_cursor`,
`prepare_after_open_cursor_no_fetch`), the DM-screened `prepare_negative_length`
and `prepare_null_handle`, and the capture-only/server
`execute_prepared_invalid_sql`.

### Parameter-marker fixture commit (this commit)

The two call names were added to `KNOWN_CALLS` in
`test-harness/src/function_baseline_replay.rs` so `catalog_calls_are_known`
passes; neither `SQLNumParams` nor `SQLDescribeParam` is in `SUPPORTED_CALLS`,
so the seven marker scenarios are auto-pending solely on those replay mappings.
No `PENDING_REPLAY` entry is added and the golden
`replayable_scenarios_are_the_expected_set` list is unchanged.

| Scenario | Classification | Outcome |
|---|---|---|
| `prepare_one_parameter_marker` | flex / portable | auto-pending: `SQLNumParams` and `SQLDescribeParam` have no replay mapping. |
| `prepare_many_parameter_markers` | flex / portable | auto-pending: `SQLNumParams` and `SQLDescribeParam` have no replay mapping. |
| `prepare_marker_in_string_literal` | flex / portable | auto-pending: `SQLNumParams` and `SQLDescribeParam` have no replay mapping. |
| `prepare_marker_in_quoted_identifiers` | flex / portable | replays green against the mock with the 2026-12-31 capture; the stale `PENDING_REPLAY` entry from PR #1181 is removed and the scenario joins the golden `replayable_scenarios_are_the_expected_set` list in the same PR. |
| `prepare_marker_in_line_comment` | flex / portable | auto-pending: `SQLNumParams` and `SQLDescribeParam` have no replay mapping. |
| `prepare_marker_in_block_comment` | flex / portable | auto-pending: `SQLNumParams` and `SQLDescribeParam` have no replay mapping. |
| `exec_direct_unbound_parameter_marker` | flex / portable | auto-pending: `SQLNumParams` has no replay mapping (the `SQLExecDirect` step is now the host-local `07002` with no sidecar request). |

When the two mappings land, the count scenarios replay against the host's
marker parser and the mock's `describe_param` records. The describe records are
data-source-defined, so only `return` is matched; the mock's `VARCHAR(10 * n)`
nullable convention need not equal SQL Server's `SQL_INTEGER`/`SQL_BIT` records.

### Quoted-identifier re-capture (2026-12-31)

Fixture revision re-capturing `prepare_marker_in_quoted_identifiers` only:
`SQLPrepare` `SQL_SUCCESS`, `SQLNumParams` `SQL_SUCCESS` with `parameterCount`
0, `SQLDescribeParam(1)` `SQL_ERROR`/`07009`. Classification stays flex /
portable. The earlier capture used `[name?column]`; the new capture uses the
ANSI SQL `"id?column"`/`"name?column"` and matches the host's `SQLNumParams`
count, so the capture deviation is gone. `SQLNumParams` and
`SQLDescribeParam` are already in `SUPPORTED_CALLS`, and the scenario replays
green against the mock. The stale `PENDING_REPLAY` entry is removed and
`prepare_marker_in_quoted_identifiers` joins the golden
`replayable_scenarios_are_the_expected_set` list (beside its six marker
siblings) in the same PR.

### Deferred closeout tests (2026-12-24, task `sqlprepare-deferred-closeout`)

- **DEF-1 (`DEF-2026-12-02-parameter-markers-are-captured-bind-exec`):** the
  new host-local direct SDK tests named under "Host-local `07002` rule" above
  (no-request `07002` for `SQLExecDirect` and `SQLExecute`, DAE and output-only
  counting, array processed count 0/no statuses, literal/comment marker scan)
  plus the existing `exec_direct_unbound_parameter_marker` scenario, which
  stays flex/portable: the host now produces the `07002` without the sidecar.
  No capture, `ScenarioDefinition`, `REQUIRED_SCENARIOS` entry, baseline
  change, golden-list entry, or `PENDING_REPLAY` entry.
- **DEF-2 (`DEF-2026-12-02-server-side-prepare-validation-is-deferr`):** the
  existing capture-only/server `prepare_invalid_sql` +
  `execute_prepared_invalid_sql` pair (no replay test; the server decides the
  deferred error) and the existing prepare scenarios that prove the query is
  stored (`prepare_twice` and `prepare_execute_valid_select`). No replay test
  is added; the pair is not replayed.

## Conflicts / pending

- **`prepare_after_exec_direct` does not show replacement.** The plan expected
  the prepare to replace the direct statement. The capture returns
  `SQL_ERROR`/`24000` because the direct SELECT opened an unfetched cursor; this
  agrees with the [SQLPrepare reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlprepare-function?view=sql-server-ver17)
  24000 "cursor open, `SQLFetch` not called" rule. The scenario is kept as
  captured, reclassified flex/dm per the 24000 policy, and does not pin
  replacement. The replacement path is observed by
  `prepare_after_close_cursor` (execute, close, then prepare succeeds).
- **Server-side prepare validation is accepted sidecar-deferred behavior**
  (`DEF-2026-12-02-server-side-prepare-validation-is-deferr`).
  `prepare_invalid_sql` succeeds and `execute_prepared_invalid_sql` fails with
  `42S02` at `SQLExecute`, matching the reference's warning that some drivers
  cannot return syntax/access errors at prepare. `SQLPrepare` stores the query
  and installs the sidecar's result metadata with no host prepare-time
  validation; `SQLExecute` surfaces the sidecar's `42S02`/`42000`. The pair
  stays capture-only/server; no host test fabricates the error.
- **Parameter markers and the host-local `07002` rule**
  (`DEF-2026-12-02-parameter-markers-are-captured-bind-exec`). The seven marker
  scenarios record what SQL Server's driver does with `?`: `SQLNumParams`
  counts real markers and ignores markers inside string literals,
  double-quoted identifiers, and `--`/`/* */` comments (counts 1, 3, and 0),
  matching the host parser in `sdk/src/odbc/parameters.rs`;
  `prepare_marker_in_quoted_identifiers` was re-captured on 2026-12-31 with the
  ANSI SQL (`"name?column"`, replacing the earlier `[name?column]` capture), so
  the capture now counts 0 and agrees with the host; the stale `PENDING_REPLAY`
  entry from PR #1181 is removed and the scenario joins the golden
  `replayable_scenarios_are_the_expected_set` list in the same PR;
  `SQLDescribeParam` reports data-source-defined records (`SQL_INTEGER` 10,
  `SQL_BIT` 1, `SQL_NO_NULLS`) and `07009` past the markers; a directly
  executed marker with nothing bound is `07002`, and a following `SQLNumParams`
  is `HY010` (Driver-Manager-screened). Binding and parameterized execution are
  the Phase 3 slice (`docs/test-specs/phase-3/sql-bind-parameter.md`), which
  reconciles the mock's `VARCHAR(10 * n)` nullable record with this SQL Server
  evidence. The host now enforces the reference's fewer-bound-than-markers
  `07002` locally before any round trip (see "Host-local `07002` rule"); the
  sidecar retains the ordering/greater-than/array per-parameter-number checks.
- **The describe record is not asserted.** `SQLDescribeParam`'s type, size,
  decimal digits, and nullability are "as defined by the data source"
  (reference), so the steps match only `return`; the captured SQL Server record
  is evidence, not a portable contract.
- **24000 cursor-state classification.** The after-fetch `24000` is produced by
  the Driver Manager; the two unfetched `24000` cases return the SQL Server
  driver's diagnostic. Per the architect's replay policy all cursor-state 24000
  paths are flex/dm (reference-only) and the host behavior is pinned by a
  host-only test.
- **Prepared-state metadata resolves three Phase 1 deferrals.**
  `num_result_cols_after_prepare`, `describe_col_after_prepare`, and
  `col_attribute_after_prepare` resolve the prepared-state items in
  `docs/deferred.md`. The executed-state captures are unchanged.
- **`SQL_NULLABLE_UNKNOWN` carriage.** The wire `Column` now carries the ODBC
  tri-state in `nullability = 6` (absent: derive 0/1 from `nullable`), and the
  prepared IRD stores it. Every captured prepared column is 0/1, so
  `describe_col_after_prepare` and `col_attribute_after_prepare` keep their
  captured values; the 2026-12-02 deferral is closed by the
  `SQL_NULLABLE_UNKNOWN carriage` fixture in `docs/test-specs/phase-1/sql-describe-col.md`.
- **Null-handle duplication.** `prepare_null_handle` and the pre-existing
  `invalid_handle_prepare` assert the same DM behavior; the new scenario exists
  to record the handle as `"null"` and is flex/dm either way. No capture was
  re-authored.
- **No timeout/cancel test.** Statement requests serialize on the environment
  transport; per-request deadlines and cancellation remain deferred to #1
  (ADR 0002). Asynchronous execution is out of scope.
