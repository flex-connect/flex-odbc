# SQLGetData (Phase 2)

This spec covers the ANSI `SQLGetData` slice with `TargetType = SQL_C_CHAR`
only. It builds on the Result/Page wire and `SQLFetch` (branch
`feature/result-page-wire`). `SQLBindCol`, the `SQL...W` entrypoints, other C
target types, `SQLCloseCursor`, `SQLFreeStmt`, `SQLPrepare`, `SQLExecute`, and
the CSV backend are out of scope and stay pending.

The captured calls retrieve a single column of the current row into a character
buffer. `SQLGetData` can be called in parts for variable-length data; the host
must track a per-column read offset for the current row and must not return
data until `SQLFetch` has positioned the cursor.

## Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdata-function?view=sql-server-ver17

## Reference digest

Verbatim from the page above. Do not paraphrase.

### Syntax

```cpp
SQLRETURN SQLGetData(
     SQLHSTMT       StatementHandle,
     SQLUSMALLINT   Col_or_Param_Num,
     SQLSMALLINT    TargetType,
     SQLPOINTER     TargetValuePtr,
     SQLLEN         BufferLength,
     SQLLEN *       StrLen_or_IndPtr);
```

### Returns

SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_NO_DATA, SQL_STILL_EXECUTING,
SQL_ERROR, or SQL_INVALID_HANDLE.

### SQLSTATE

When **SQLGetData** returns either SQL_ERROR or SQL_SUCCESS_WITH_INFO, an
associated SQLSTATE value can be obtained by calling **SQLGetDiagRec** with a
*HandleType* of SQL_HANDLE_STMT and a *Handle* of *StatementHandle*. The
following table lists the SQLSTATE values commonly returned by **SQLGetData**
and explains each one in the context of this function; the notation "(DM)"
precedes the descriptions of SQLSTATEs returned by the Driver Manager. The
return code associated with each SQLSTATE value is SQL_ERROR, unless noted
otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 01004 | String data, right truncated | Not all of the data for the specified column, *Col_or_Param_Num*, could be retrieved in a single call to the function. SQL_NO_TOTAL or the length of the data remaining in the specified column prior to the current call to **SQLGetData** is returned in \**StrLen_or_IndPtr*. (Function returns SQL_SUCCESS_WITH_INFO.) For more information on using multiple calls to **SQLGetData** for a single column, see "Comments." |
| 01S07 | Fractional truncation | The data returned for one or more columns was truncated. For numeric data types, the fractional part of the number was truncated. For time, timestamp, and interval data types containing a time component, the fractional portion of the time was truncated. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 07006 | Restricted data type attribute violation | The data value of a column in the result set cannot be converted to the C data type specified by the argument *TargetType*. |
| 07009 | Invalid descriptor index | The value specified for the argument *Col_or_Param_Num* was 0, and the SQL_ATTR_USE_BOOKMARKS statement attribute was set to SQL_UB_OFF. The value specified for the argument *Col_or_Param_Num* was greater than the number of columns in the result set. The *Col_or_Param_Num* value was not equal to the ordinal of the parameter that is available. (DM) The specified column was bound. This description does not apply to drivers that return the SQL_GD_BOUND bitmask for the SQL_GETDATA_EXTENSIONS option in **SQLGetInfo**. (DM) The number of the specified column was less than or equal to the number of the highest bound column. This description does not apply to drivers that return the SQL_GD_ANY_COLUMN bitmask for the SQL_GETDATA_EXTENSIONS option in **SQLGetInfo**. (DM) The application has already called **SQLGetData** for the current row; the number of the column specified in the current call was less than the number of the column specified in the preceding call; and the driver does not return the SQL_GD_ANY_ORDER bitmask for the SQL_GETDATA_EXTENSIONS option in **SQLGetInfo**. (DM) The *TargetType* argument was SQL_ARD_TYPE, and the *Col_or_Param_Num* descriptor record in the ARD failed the consistency check. (DM) The *TargetType* argument was SQL_ARD_TYPE, and the value in the SQL_DESC_COUNT field of the ARD was less than the *Col_or_Param_Num* argument. |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| 22002 | Indicator variable required but not supplied | *StrLen_or_IndPtr* was a null pointer and NULL data was retrieved. |
| 22003 | Numeric value out of range | Returning the numeric value (as numeric or string) for the column would have caused the whole (as opposed to fractional) part of the number to be truncated. For more information, see Appendix D: Data Types. |
| 22007 | Invalid datetime format | The character column in the result set was bound to a C date, time, or timestamp structure, and the value in the column was an invalid date, time, or timestamp, respectively. For more information, see Appendix D: Data Types. |
| 22012 | Division by zero | A value from an arithmetic expression that resulted in division by zero was returned. |
| 22015 | Interval field overflow | Assigning from an exact numeric or interval SQL type to an interval C type caused a loss of significant digits in the leading field. When returning data to an interval C type, there was no representation of the value of the SQL type in the interval C type. |
| 22018 | Invalid character value for cast specification | A character column in the result set was returned to a character C buffer, and the column contained a character for which there was no representation in the character set of the buffer. The C type was an exact or approximate numeric, a datetime, or an interval data type; the SQL type of the column was a character data type; and the value in the column was not a valid literal of the bound C type. |
| 24000 | Invalid cursor state | (DM) The function was called without first calling **SQLFetch** or **SQLFetchScroll** to position the cursor on the row of data required. (DM) The *StatementHandle* was in an executed state, but no result set was associated with the *StatementHandle*. A cursor was open on the *StatementHandle* and **SQLFetch** or **SQLFetchScroll** had been called, but the cursor was positioned before the start of the result set or after the end of the result set. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
| HY003 | Program type out of range | (DM) The argument *TargetType* was not a valid data type, SQL_C_DEFAULT, SQL_ARD_TYPE (in case of retrieving column data), or SQL_APD_TYPE (in case of retrieving parameter data). (DM) The argument *Col_or_Param_Num* was 0, and the argument *TargetType* was not SQL_C_BOOKMARK for a fixed-length bookmark or SQL_C_VARBOOKMARK for a variable-length bookmark. |
| HY008 | Operation canceled | Asynchronous processing was enabled for the *StatementHandle*. The function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle*, and then the function was called again on the *StatementHandle*. The function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle* from a different thread in a multithread application, and then the function was called again on the *StatementHandle*. |
| HY009 | Invalid use of null pointer | (DM) The argument *TargetValuePtr* was a null pointer. |
| HY010 | Function sequence error | (DM) The specified *StatementHandle* was not in an executed state. The function was called without first calling **SQLExecDirect**, **SQLExecute** or a catalog function. (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. This asynchronous function was still executing when the **SQLGetData** function was called. (DM) An asynchronously executing function (not this one) was called for the *StatementHandle* and was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for the *StatementHandle* and returned SQL_NEED_DATA. This function was called before data was sent for all data-at-execution parameters or columns. (DM) The *StatementHandle* was in an executed state, but no result set was associated with the *StatementHandle*. A call to **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** returned SQL_PARAM_DATA_AVAILABLE, but **SQLGetData** was called, instead of **SQLParamData**. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY090 | Invalid string or buffer length | (DM) The value specified for argument *BufferLength* was less than 0. The value specified for argument *BufferLength* was less than 4, the *Col_or_Param_Num* argument was set to 0, and the driver was an ODBC 2.*x* driver. |
| HY109 | Invalid cursor position | The cursor was positioned (by **SQLSetPos**, **SQLFetch**, **SQLFetchScroll**, or **SQLBulkOperations**) on a row that had been deleted or could not be fetched. The cursor was a forward-only cursor, and the rowset size was greater than one. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see **SQLEndTran Function**. |
| HYC00 | Optional feature not implemented | The driver or data source does not support use of **SQLGetData** with multiple rows in **SQLFetchScroll**. This description does not apply to drivers that return the SQL_GD_BLOCK bitmask for the SQL_GETDATA_EXTENSIONS option in **SQLGetInfo**. The driver or data source does not support the conversion specified by the combination of the *TargetType* argument and the SQL data type of the corresponding column. This error applies only when the SQL data type of the column was mapped to a driver-specific SQL data type. The driver supports only ODBC 2.*x*, and the argument *TargetType* was one of the following: SQL_C_NUMERIC SQL_C_SBIGINT SQL_C_UBIGINT and any of the interval C data types listed in C Data Types in Appendix D: Data Types. The driver only supports ODBC versions prior to 3.50, and the argument *TargetType* was SQL_C_GUID. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL_ATTR_CONNECTION_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver corresponding to the *StatementHandle* does not support the function. |
| IM017 | Polling is disabled in asynchronous notification mode | Whenever the notification model is used, polling is disabled. |
| IM018 | **SQLCompleteAsync** has not been called to complete the previous asynchronous operation on this handle. | If the previous function call on the handle returns SQL_STILL_EXECUTING and if notification mode is enabled, **SQLCompleteAsync** must be called on the handle to do post-processing and complete the operation. |

### Argument rules

*TargetValuePtr* [Output] Pointer to the buffer in which to return the data.

*TargetValuePtr* cannot be NULL.

*BufferLength* [Input] Length of the \**TargetValuePtr* buffer in bytes.

The driver uses *BufferLength* to avoid writing past the end of the
\**TargetValuePtr* buffer when returning variable-length data, such as character
or binary data. Note that the driver counts the null-termination character when
returning character data to \**TargetValuePtr*. \**TargetValuePtr* must
therefore contain space for the null-termination character, or the driver will
truncate the data.

When the driver returns fixed-length data, such as an integer or a date
structure, the driver ignores *BufferLength* and assumes the buffer is large
enough to hold the data. It is therefore important for the application to
allocate a large enough buffer for fixed-length data or the driver will write
past the end of the buffer.

**SQLGetData** returns SQLSTATE HY090 (Invalid string or buffer length) when
*BufferLength* is less than 0 but not when *BufferLength* is 0.

*StrLen_or_IndPtr* [Output] Pointer to the buffer in which to return the length
or indicator value. If this is a null pointer, no length or indicator value is
returned. This returns an error when the data being fetched is NULL.

### Retrieving Data with SQLGetData

To return data for the specified column, **SQLGetData** performs the following
sequence of steps:

1. Returns SQL_NO_DATA if it has already returned all of the data for the
   column.
2. Sets \**StrLen_or_IndPtr* to SQL_NULL_DATA if the data is NULL. If the data
   is NULL and *StrLen_or_IndPtr* was a null pointer, **SQLGetData** returns
   SQLSTATE 22002 (Indicator variable required but not supplied).

   If the data for the column is not NULL, **SQLGetData** proceeds to step 3.

Notes drawn from the reference:

- `SQLGetData(StatementHandle, ColumnNumber, TargetType, TargetValuePtr,
  BufferLength, StrLen_or_IndPtr)` returns `SQL_SUCCESS`,
  `SQL_SUCCESS_WITH_INFO`, `SQL_NO_DATA`, `SQL_STILL_EXECUTING`, `SQL_ERROR`,
  or `SQL_INVALID_HANDLE`.
- Columns are numbered from 1; column 0 is the bookmark column and can be
  specified only with bookmarks enabled. `07009` (invalid descriptor index)
  covers column 0 with bookmarks off and a column number greater than the
  number of columns in the result set.
- `24000` (invalid cursor state; marked (DM)) is returned when `SQLGetData` is
  called without first calling `SQLFetch`/`SQLFetchScroll` to position the
  cursor on the row. `HY010` (function sequence error; marked (DM)) is a
  different case: the statement is not in an executed state at all (no
  `SQLExecDirect`/`SQLExecute`).
- For NULL data the driver sets `*StrLen_or_IndPtr` to `SQL_NULL_DATA` and
  returns `SQL_SUCCESS`. With a null indicator pointer and NULL data, step 2
  requires `SQL_ERROR` / `22002`; `22002` is not marked (DM), so the driver
  returns it. Covered by `get_data_null_indicator` below.
- `TargetValuePtr` cannot be NULL. `HY009` is marked (DM), so the Driver
  Manager screens it before the driver; there is no `BufferLength` exception.
  `BufferLength` 0 is legal for a non-null target (`HY090` applies only to a
  negative length). Covered by `get_data_null_target` and
  `get_data_null_target_zero_length` below.
- `BufferLength` less than 0 is `HY090`; `BufferLength` 0 is allowed. For
  character data, a buffer too small to hold the null-termination character
  returns `SQL_SUCCESS_WITH_INFO` / `01004` (string data, right truncated); a
  numeric conversion that loses the whole part returns `22003` (numeric value
  out of range).
- Variable-length data can be read in parts. Each call returns the next part;
  when all data for the column has been returned, the next call returns
  `SQL_NO_DATA` (fixed-length data behaves the same: every call after the first
  is `SQL_NO_DATA`). The final valid call returns `SQL_SUCCESS` and the
  remaining length, never `SQL_NO_TOTAL` or zero.
- Successive reads of the same column continue from the prior offset; reading a
  different column invalidates the earlier offset. The offset resets when the
  cursor moves to a new row.

## Scenarios

Existing (kept; used by this spec):

- `get_data_by_column` (flex / portable) — executes
  `select customer_id from customers order by customer_id`, fetches the first
  row, and reads column 1 with `SQL_C_CHAR` and a 64-byte buffer.
- `get_data_truncation` (flex / portable) — executes
  `select name from customers order by customer_id`, fetches the first row,
  reads column 1 with a 3-byte buffer (`01004`), then reads the same column
  again with a 64-byte buffer.

Added by this fixture commit, appended to the end of the `Fetch` domain list
after `fetch_empty_result_set` (the catalog order stays insertion-only):

- `get_data_before_fetch` (flex / portable) — execute a result set, then call
  `SQLGetData` without `SQLFetch`. Captures `SQL_ERROR` / `24000`.
- `get_data_null_value` (flex / portable) — execute
  `select cast(null as int) as nullable_value`, fetch, then read column 1.
  Captures `SQL_SUCCESS` with the `SQL_NULL_DATA` indicator.
- `get_data_invalid_column` (flex / portable) — execute a one-column result
  set, fetch, then call `SQLGetData` for column 0 and for column 2 (beyond the
  result set). Both capture `SQL_ERROR` / `07009`.
- `get_data_no_data_after_read` (flex / portable) — execute, fetch, read column
  1 once (complete value), then read column 1 again in the same row. The second
  call captures `SQL_NO_DATA`.
- `get_data_buffer_length_zero` (flex / portable) — execute the name query,
  fetch, then read column 1 with `BufferLength = 0`. Captures
  `SQL_SUCCESS_WITH_INFO` / `01004`, not `HY090`.

`ScenarioContext.GetData` needed no change: it already records the column,
target type, buffer length, indicator, and value, and auto-numbers repeated
calls (`get_data`, `get_data_2`, ...).

## Expected outcomes

From `test-data/expected/function-baselines.json` (64 scenarios). Only
assert steps are asserted. `indicator` and `text` are recorded for every
`SQLGetData` step; only `get_data_null_value` matches `result`.

| Scenario | Step id | SQL / call | Return | SQLSTATE | Match |
|---|---|---|---|---|---|
| `get_data_by_column` | `exec_direct` | `SQLExecDirect(stmt, "select customer_id from customers order by customer_id")` | `SQL_SUCCESS` | — | return |
| `get_data_by_column` | `fetch` | `SQLFetch(stmt)` | `SQL_SUCCESS` | — | return |
| `get_data_by_column` | `get_data` | `SQLGetData(stmt, 1, SQL_C_CHAR, 64)`; indicator 1, text `"1"` | `SQL_SUCCESS` | — | return |
| `get_data_truncation` | `exec_direct` | `SQLExecDirect(stmt, "select name from customers order by customer_id")` | `SQL_SUCCESS` | — | return |
| `get_data_truncation` | `fetch` | `SQLFetch(stmt)` | `SQL_SUCCESS` | — | return |
| `get_data_truncation` | `get_data` | `SQLGetData(stmt, 1, SQL_C_CHAR, 3)`; indicator 9, text `"A"` | `SQL_SUCCESS_WITH_INFO` | `01004` | return, sql_state |
| `get_data_truncation` | `get_data_2` | `SQLGetData(stmt, 1, SQL_C_CHAR, 64)`; indicator 4, text `"lice"` | `SQL_SUCCESS` | — | return |
| `get_data_before_fetch` | `exec_direct` | `SQLExecDirect(stmt, "select customer_id from customers order by customer_id")` | `SQL_SUCCESS` | — | return |
| `get_data_before_fetch` | `get_data` | `SQLGetData(stmt, 1, SQL_C_CHAR, 64)` | `SQL_ERROR` | `24000` | return, sql_state |
| `get_data_null_value` | `exec_direct` | `SQLExecDirect(stmt, "select cast(null as int) as nullable_value")` | `SQL_SUCCESS` | — | return |
| `get_data_null_value` | `fetch` | `SQLFetch(stmt)` | `SQL_SUCCESS` | — | return |
| `get_data_null_value` | `get_data` | `SQLGetData(stmt, 1, SQL_C_CHAR, 64)`; indicator -1, text null | `SQL_SUCCESS` | — | return, result |
| `get_data_invalid_column` | `exec_direct` | `SQLExecDirect(stmt, "select customer_id from customers order by customer_id")` | `SQL_SUCCESS` | — | return |
| `get_data_invalid_column` | `fetch` | `SQLFetch(stmt)` | `SQL_SUCCESS` | — | return |
| `get_data_invalid_column` | `get_data` | `SQLGetData(stmt, 0, SQL_C_CHAR, 64)` | `SQL_ERROR` | `07009` | return, sql_state |
| `get_data_invalid_column` | `get_data_2` | `SQLGetData(stmt, 2, SQL_C_CHAR, 64)` | `SQL_ERROR` | `07009` | return, sql_state |
| `get_data_no_data_after_read` | `exec_direct` | `SQLExecDirect(stmt, "select customer_id from customers order by customer_id")` | `SQL_SUCCESS` | — | return |
| `get_data_no_data_after_read` | `fetch` | `SQLFetch(stmt)` | `SQL_SUCCESS` | — | return |
| `get_data_no_data_after_read` | `get_data` | `SQLGetData(stmt, 1, SQL_C_CHAR, 64)`; indicator 1, text `"1"` | `SQL_SUCCESS` | — | return |
| `get_data_no_data_after_read` | `get_data_2` | `SQLGetData(stmt, 1, SQL_C_CHAR, 64)` | `SQL_NO_DATA` | — | return, sql_state |
| `get_data_buffer_length_zero` | `exec_direct` | `SQLExecDirect(stmt, "select name from customers order by customer_id")` | `SQL_SUCCESS` | — | return |
| `get_data_buffer_length_zero` | `fetch` | `SQLFetch(stmt)` | `SQL_SUCCESS` | — | return |
| `get_data_buffer_length_zero` | `get_data` | `SQLGetData(stmt, 1, SQL_C_CHAR, 0)`; indicator 10, text `""` | `SQL_SUCCESS_WITH_INFO` | `01004` | return, sql_state |

Captured detail the coder needs:

- `get_data_before_fetch` captures `24000`, not `HY010`: the statement was
  executed, so the failure is the cursor-position rule (“called without first
  calling SQLFetch”). The reference lists both states separately and agrees with
  the capture. The message is the Driver Manager’s “Invalid cursor state”; it
  is recorded but never matched.
- `get_data_invalid_column`: column 0 captures `07009` with the Driver
  Manager’s message; column 2 (the result has one column) captures `07009` with
  the SQL Server driver’s message. Only the SQLSTATE is asserted.
- `get_data_null_value` is the only new step that matches `result`; it asserts
  `{indicator: -1, text: null}` (`SQL_NULL_DATA`).
- `get_data_buffer_length_zero`: `BufferLength = 0` is legal (`HY090` is only
  for negative lengths). On the NVARCHAR name column the driver returns
  `01004`; the indicator is recorded (10) but not matched. During iteration the
  same call on the INTEGER `customer_id` column returned `SQL_ERROR` / `22003`
  (numeric value out of range) because the whole numeric value was lost; the
  scenario deliberately pins the character-column truncation path.
- `get_data_truncation` indicator 9 on the first partial read and
  `get_data_buffer_length_zero` indicator 10 are SQL Server–specific
  source-length values for the NVARCHAR-to-`SQL_C_CHAR` conversion; the
  reference describes the converted length. The fixture leaves `result`
  unmatched on these steps so replay does not pin the discrepancy. See
  `docs/deferred.md` and “Conflicts / pending”.
- Every scenario's `connect` setup step returns `SQL_SUCCESS_WITH_INFO` with
  the SQL Server `01000` informational records; setup steps are skipped.

## Mock sidecar data

The mock currently returns six rows of `Row::default()` (no cells) for any
query without `where 1 = 0` and always advertises the single `customer_id`
column. SQLGetData replay needs the real cells, encoded per the protocol
convention (UTF-8 `value` bytes, `indicator` = byte length, `null = true` for a
NULL cell):

| Query (exact) | Rows | Column metadata | Cells (row order) |
|---|---|---|---|
| `select customer_id from customers order by customer_id` | 6 | `customer_id`, `type_code` 4 (`SQL_INTEGER`), `column_size` 10, `decimal_digits` 0, `nullable` false | `"1"`, `"2"`, `"3"`, `"4"`, `"5"`, `"6"` (indicator 1 each) |
| `select name from customers order by customer_id` | 6 | `name`, `type_code` -9 (`SQL_WVARCHAR`), `column_size` 64, `decimal_digits` 0, `nullable` false | `"Alice"`, `"Bob"`, `"Carol"`, `"Dan"`, `"Eve"`, `"Frank"` (indicators 5, 3, 5, 3, 3, 5) |
| `select cast(null as int) as nullable_value` | 1 | `nullable_value`, `type_code` 4 (`SQL_INTEGER`), `column_size` 10, `decimal_digits` 0, `nullable` true | one cell `{null: true}` |
| any query containing `where 1 = 0` | 0 | (unchanged) | — |

The scenarios read only the first row of each result, but the remaining cells
should be populated so the mock matches SQL Server and later scenarios do not
need to change it. The `fetch-batches` mode and `where 1 = 0` empty-result
behavior stay as they are. If only the first row is populated, the
`get_data_*` scenarios still replay, but that is a mock shortcut, not the
captured server behavior.

Host behavior implied by the captures (for the coder's implementation and
conformance test): `SQLGetData` requires a fetched current row (else `24000`),
tracks a per-column offset for the row (reset by each `SQLFetch`), writes at
most `BufferLength - 1` bytes plus a null terminator for `SQL_C_CHAR`, returns
`01004` while data remains, and returns `SQL_NO_DATA` once the column is
exhausted. A NULL cell returns `SQL_NULL_DATA` in the indicator.

## Replay plan

- `DriverApi` methods needed:
  - `get_data(stmt, column, target_type, buffer, buffer_length)` — the new
    mapping for capture call `SQLGetData`. The buffer is `buffer_length` bytes
    (0 is legal) and the method also reports the indicator so the runner can
    build `result`. The runner must populate `result` for
    `get_data_null_value` (matched) and may report it for other steps.
    `target_type` comes from the step's `targetType` arg (`SQL_C_CHAR` = 1),
    `column` and `bufferLength` from the step args.
  - Existing mappings already used by the green scenarios: `alloc_handle`,
    `set_env_attr`, `driver_connect`, `exec_direct`, `fetch`.
- Replay test location and scenario filter: the coverage test
  `function_baselines_replay_against_the_mock` in
  `test-harness/tests/function_baseline_replay.rs` drives
  `function_baseline_replay::replay_document`; the harness CLI runs the whole replay with
  `--replay`, and a focused conformance test can call
  `function_baseline_replay::replay_scenario` for one scenario.
- `PENDING_REPLAY` entries this original fixture added: **none**. The replay
  runner had no mapping for `SQLGetData`, so all seven scenarios were
  auto-pending; the golden set pin in `replayable_scenarios_are_the_expected_set`
  was not edited by that fixture commit. The later argument-validation
  scenarios (`get_data_null_indicator`, `get_data_null_target`,
  `get_data_null_target_zero_length`) are covered by "Argument validation (this
  fixture commit)" below; that section adds one `PENDING_REPLAY` entry.
- Assertions: `step_matches` over the steps above (only the fields named by
  each step's `match` list; setup steps skipped).
- Fixture-commit totals against the mock at the original landing: **20 passed,
  34 pending, 0 failed** (54 policy-admitted scenarios = 20 replayable + 31
  auto-pending + 3 explicit `PENDING_REPLAY`). Current-run totals are reported
  by the gate, not pinned here.

Per-scenario outcome after the coder maps `SQLGetData` and populates the mock:

| Scenario | Classification | Fixture commit | After `SQLGetData` lands |
|---|---|---|---|
| `get_data_by_column` | flex / portable | auto-pending on `SQLGetData` | **green**; enters the golden set |
| `get_data_truncation` | flex / portable | auto-pending on `SQLGetData` | **green**; enters the golden set |
| `get_data_before_fetch` | flex / portable | auto-pending on `SQLGetData` | **green**; enters the golden set |
| `get_data_null_value` | flex / portable | auto-pending on `SQLGetData` | **green**; enters the golden set |
| `get_data_invalid_column` | flex / portable | auto-pending on `SQLGetData` | **green**; enters the golden set |
| `get_data_no_data_after_read` | flex / portable | auto-pending on `SQLGetData` | **green**; enters the golden set |
| `get_data_buffer_length_zero` | flex / portable | auto-pending on `SQLGetData` | **green**; enters the golden set |

Post-implementation expectation: the golden set grows from **20 to 27** by
adding exactly `get_data_before_fetch`, `get_data_buffer_length_zero`,
`get_data_by_column`, `get_data_invalid_column`,
`get_data_no_data_after_read`, `get_data_null_value`, and
`get_data_truncation`. The run becomes **27 passed, 27 pending, 0 failed**.
`SQLBindCol` is not needed for any of them. `free_stmt_close_with_open_cursor`
and `close_cursor_then_fetch` stay pending on `SQLFreeStmt`/`SQLCloseCursor`;
`fetch_before_execute` stays pending on `SQLPrepare`.

If the mock cells or the host cursor state are wrong, the affected scenarios
stay red and must go to `PENDING_REPLAY` with a deviation reason and a
`docs/deferred.md` entry; do not add them to the golden list to make the suite
pass.

## Conflicts / pending

- **`get_data_before_fetch` is `24000`, not `HY010`.** The task expectation was
  `HY010`, but the capture returns `SQL_ERROR` / `24000` and the reference
  documents exactly that for “called without first calling SQLFetch”. The
  reference and capture agree, so there is no capture/reference conflict and no
  deferred item; the host must reproduce `24000` for direct-FFI callers (the
  DM's message is recorded but unmatched).
- **NVARCHAR-to-`SQL_C_CHAR` indicator discrepancy.** The reference says the
  indicator is the converted length before truncation (5 for `"Alice"`); the
  SQL Server driver reports 9 on the buffer-3 partial read, 10 on the
  zero-length read, and 4 on the final call. Recorded in `docs/deferred.md`
  under “SQLGetData (Phase 2)”. The fixture leaves `result` unmatched on the
  truncated/zero-buffer steps, so the coder can follow the reference without
  failing replay; whether the host should mimic the SQL Server indicator is an
  architect/user decision.
- **Zero-buffer behavior depends on the source type.** The pinned scenario uses
  the character column (`01004`); the same zero-length call on the integer
  `customer_id` column captured `22003`, consistent with the reference's
  numeric-loss rule. Only the character case is in the fixture.
- **No SQLBindCol.** None of these scenarios binds a column; `SQLGetData`
  reads unbound columns only. Binding and mixed bound/unbound columns are
  deferred with `SQLBindCol`.
- **Other terminal calls remain pending.** `SQLCloseCursor` and `SQLFreeStmt`
  are still unmapped (`close_cursor_then_fetch`,
  `free_stmt_close_with_open_cursor`), and `SQLPrepare` is unmapped
  (`fetch_before_execute`); this slice does not depend on them.
- **No timeout/cancel test.** Per-request deadlines and cancellation remain
  deferred to #1 (ADR 0002).

## Argument validation (this fixture commit)

This commit pins the two argument-validation gaps recorded in
`docs/deferred.md` (“SQLGetData argument-validation deviations”): NULL data with
no indicator (`22002`) and a null character target (`HY009`). No new host or
wire behavior is designed; the reference digest above is the normative source.

### Scenarios

Appended to the end of the `Fetch` domain list after `get_data_null_repeated`
(the catalog order is insertion-only):

- `get_data_null_indicator` (flex / portable) — execute
  `select cast(null as int) as nullable_value`, fetch, then
  `SQLGetData(stmt, 1, SQL_C_CHAR, 64, StrLen_or_IndPtr = NULL)`. Captures
  `SQL_ERROR` / `22002` from the SQL Server driver (origin `driver`, native
  error 0).
- `get_data_null_target` (flex / dm) — same result and row, then
  `SQLGetData(stmt, 1, SQL_C_CHAR, 64, TargetValuePtr = NULL)`. Captures
  `SQL_ERROR` / `HY009` from the Driver Manager.
- `get_data_null_target_zero_length` (flex / dm) — the same call with
  `BufferLength = 0`. Captures `SQL_ERROR` / `HY009`, proving there is no
  zero-length exception.

`ScenarioContext.GetData` gained `nullIndicator` and `nullTarget` flags and
records `"nullIndicator": true` / `"nullTarget": true` in the step args only
when set, so every existing `SQLGetData` step keeps its captured args. The
helper records no `result` for those calls (there is no observable write, and
the reference leaves the buffer undefined after an error). `Odbc32` gained
`SQLGetDataPointer`, the same `SQLGetData` entrypoint with an explicit
indicator pointer.

### Expected outcomes

Only assert steps are asserted; the `alloc_*`, `set_env_attr`, and `connect`
setup steps are skipped. All three scenarios use the same two assert steps
before the call (`exec_direct` and `fetch`, both `SQL_SUCCESS`, matching
`return`).

| Scenario | Call | Return | SQLSTATE | Match |
|---|---|---|---|---|
| `get_data_null_indicator` | `SQLGetData(stmt, 1, SQL_C_CHAR, 64, NULL)` | `SQL_ERROR` | `22002` | return, sql_state |
| `get_data_null_target` | `SQLGetData(stmt, 1, SQL_C_CHAR, 64, target NULL)` | `SQL_ERROR` | `HY009` | return, sql_state |
| `get_data_null_target_zero_length` | `SQLGetData(stmt, 1, SQL_C_CHAR, 0, target NULL)` | `SQL_ERROR` | `HY009` | return, sql_state |

Captured detail the coder needs:

- `22002` is returned by the SQL Server driver, not the Driver Manager, and is
  not marked (DM) in the reference. Only the SQLSTATE is asserted; the driver
  message text is recorded and never matched.
- `HY009` is marked (DM); the captured message is
  “[Microsoft][ODBC Driver Manager] Invalid argument value”. The Driver
  Manager screens both null-target calls before the driver is entered, which is
  why they are `dm` and reference-only.
- The null-target calls are made on a fetched row with a NULL cell; that does
  not matter because the DM rejects the null target before the driver. A
  non-null cell would capture the same SQLSTATE.

### Host behavior implied

The host must reproduce the reference for direct-FFI callers, which bypass the
Driver Manager:

1. In `result_set::get_data`, the step-1 consumed-column check stays first: a
   column already returned (including a NULL cell consumed by an earlier read)
   answers `SQL_NO_DATA`. Only then, if the cell is NULL and
   `StrLen_or_IndPtr` is null, record `SQL_ERROR` / `22002`; do not fall through
   to the `SQL_SUCCESS` / `SQL_NULL_DATA` path.
2. A null `TargetValuePtr` is `SQL_ERROR` / `HY009` for a character target
   regardless of `BufferLength`, including 0. The current character-target
   check only rejects a null target when `BufferLength > 0`; remove that
   exception. `BufferLength` 0 with a non-null target stays legal (the existing
   `get_data_buffer_length_zero` scenario must stay green), and a negative
   `BufferLength` stays `HY090`.
3. Fixed-length targets already reject a null target unconditionally; keep
   that behavior.

### Replay plan

- `DriverApi` methods needed: the existing `get_data_bytes` mapping must gain
  the captured `nullIndicator` argument so it can pass a null
  `StrLen_or_IndPtr` (a nullable-indicator variant of the call). The null-target
  scenarios are never replayed, so their `nullTarget` argument needs no mapping.
- Fixture commit: `get_data_null_indicator` is in `PENDING_REPLAY` with the
  reason that the mapping always supplies an indicator and the host currently
  returns `SQL_SUCCESS` / `SQL_NULL_DATA`; the other two are `flex` / `dm`,
  which the replay policy does not admit, so they are reference-only. The
  golden set is unchanged.
- After the coder adds the mapping variant and implements the two checks, the
  `PENDING_REPLAY` entry must be removed in the same commit and
  `get_data_null_indicator` enters the golden set. The staleness test will name
  the entry if it is left behind.
- Replay test location: `function_baselines_replay::replay_document` in
  `test-harness/src/function_baseline_replay.rs`; the coverage and golden-set
  pins are `every_flex_portable_scenario_is_replayed_or_pending`,
  `pending_entries_name_real_flex_portable_scenarios`, and
  `replayable_scenarios_are_the_expected_set` in that module.
- Assertions: `step_matches` over the table above (setup skipped).
- Fixture-commit verification: `cargo test -q -p flex-odbc-test-harness --
  --test-threads=1` passes (53 lib tests, plus the integration suites).

### Conflicts / pending

- No reference/capture conflict. The SQL Server driver returns `22002` for the
  null indicator exactly as the reference requires, and the Driver Manager
  returns `HY009` for the null target at both `BufferLength` values.
- `get_data_null_indicator` is pending only on the coder's mapping variant and
  the host `22002` check; the capture itself is final.
