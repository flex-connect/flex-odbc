# SQLFetch (Phase 2)

This spec covers the `SQLFetch` slice only. The function is implemented early,
out of phase order, at the user's request: it lands before `SQLFreeStmt`,
`SQLPrepare`, `SQLExecute`, and the Phase 1 metadata functions
(`SQLNumResultCols`, `SQLDescribeCol`, `SQLRowCount`). `SQLGetData`,
`SQLBindCol`, `SQLCloseCursor`, `SQLFreeStmt`, `SQLPrepare`, `SQLExecute`, and
`SQLFetchScroll` are out of scope and stay pending.

`SQLFetch` advances the cursor and reports `SQL_SUCCESS` / `SQL_NO_DATA`. No
column data can be read yet: there is no `SQLBindCol` binding and no
`SQLGetData`, so the scenarios assert return codes only. The reference states
that when no columns are bound `SQLFetch` returns no data but still moves the
cursor forward, which is exactly the behavior this slice proves.

## Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlfetch-function?view=sql-server-ver17

Key reference points used here:

- `SQLFetch(StatementHandle)` returns `SQL_SUCCESS`,
  `SQL_SUCCESS_WITH_INFO`, `SQL_NO_DATA`, `SQL_STILL_EXECUTING`, `SQL_ERROR`,
  or `SQL_INVALID_HANDLE`.
- `SQLFetch` may be called only while a result set exists: after a call that
  creates a result set and before the cursor is closed. When the statement was
  never executed, the Driver Manager returns `SQL_ERROR` / `HY010`
  (function sequence error; marked (DM) in the reference). flex-odbc must return
  the same from direct FFI, where no Driver Manager screens the call.
- When the result set is created the cursor is positioned before the start; the
  first `SQLFetch` is equivalent to `SQLFetchScroll(SQL_FETCH_NEXT)`. If the
  first row of the new rowset is after the end, `SQLFetch` returns
  `SQL_NO_DATA`.
- If no columns are bound, `SQLFetch` returns no data but does move the cursor.
- `SQLFetch` can return `SQL_SUCCESS_WITH_INFO` with `01004` (truncation) or
  `01S07` (fractional truncation) only for bound columns; without bindings
  those paths are unreachable.

## Reference digest

Verbatim from the page above. Do not paraphrase.

### Syntax

```cpp
SQLRETURN SQLFetch(
     SQLHSTMT     StatementHandle);
```

### Arguments

*StatementHandle* [Input] Statement handle.

### Returns

SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_NO_DATA, SQL_STILL_EXECUTING, SQL_ERROR, or SQL_INVALID_HANDLE.

### SQLSTATE

When **SQLFetch** returns either SQL_ERROR or SQL_SUCCESS_WITH_INFO, an associated SQLSTATE value can be obtained by calling **SQLGetDiagRec** with a *HandleType* of SQL_HANDLE_STMT and a *Handle* of *StatementHandle*. The following table lists the SQLSTATE values typically returned by **SQLFetch** and explains each one in the context of this function; the notation "(DM)" precedes the descriptions of SQLSTATEs returned by the Driver Manager. The return code associated with each SQLSTATE value is SQL_ERROR, unless noted otherwise. If an error occurs on a single column, **SQLGetDiagField** can be called with a *DiagIdentifier* of SQL_DIAG_COLUMN_NUMBER to determine the column the error occurred on; and **SQLGetDiagField** can be called with a *DiagIdentifier* of SQL_DIAG_ROW_NUMBER to determine the row that contains that column.

For all those SQLSTATEs that can return SQL_SUCCESS_WITH_INFO or SQL_ERROR (except 01xxx SQLSTATEs), SQL_SUCCESS_WITH_INFO is returned if an error occurs on one or more, but not all, rows of a multirow operation, and SQL_ERROR is returned if an error occurs on a single-row operation.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 01004 | String data, right truncated | String or binary data returned for a column resulted in the truncation of nonblank character or non-NULL binary data. If it was a string value, it was right-truncated. |
| 01S01 | Error in row | An error occurred while fetching one or more rows. (If this SQLSTATE is returned when an ODBC 3.*x* application is working with an ODBC 2.*x* driver, it can be ignored.) |
| 01S07 | Fractional truncation | The data returned for a column was truncated. For numeric data types, the fractional part of the number was truncated. For time, timestamp, and interval data types that contain a time component, the fractional part of the time was truncated. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 07006 | Restricted data type attribute violation | The data value of a column in the result set could not be converted to the data type specified by *TargetType* in **SQLBindCol**. Column 0 was bound with a data type of SQL_C_BOOKMARK, and the SQL_ATTR_USE_BOOKMARKS statement attribute was set to SQL_UB_VARIABLE. Column 0 was bound with a data type of SQL_C_VARBOOKMARK, and the SQL_ATTR_USE_BOOKMARKS statement attribute was not set to SQL_UB_VARIABLE. |
| 07009 | Invalid descriptor index | The driver was an ODBC 2.*x* driver that does not support **SQLExtendedFetch**, and a column number specified in the binding for a column was 0. Column 0 was bound, and the SQL_ATTR_USE_BOOKMARKS statement attribute was set to SQL_UB_OFF. |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| 22001 | String data, right truncated | A variable-length bookmark returned for a column was truncated. |
| 22002 | Indicator variable required but not supplied | NULL data was fetched into a column whose *StrLen_or_IndPtr* set by **SQLBindCol** (or SQL_DESC_INDICATOR_PTR set by **SQLSetDescField** or **SQLSetDescRec**) was a null pointer. |
| 22003 | Numeric value out of range | Returning the numeric value as numeric or string for one or more bound columns would have caused the whole (as opposed to fractional) part of the number to be truncated. For more information, see [Converting Data from SQL to C Data Types](../appendixes/converting-data-from-sql-to-c-data-types) in Appendix D: Data Types. |
| 22007 | Invalid datetime format | A character column in the result set was bound to a date, time, or timestamp C structure, and a value in the column was, respectively, an invalid date, time, or timestamp. |
| 22012 | Division by zero | A value from an arithmetic expression was returned, which resulted in division by zero. |
| 22015 | Interval field overflow | Assigning from an exact numeric or interval SQL type to an interval C type caused a loss of significant digits in the leading field. When fetching data to an interval C type, there was no representation of the value of the SQL type in the interval C type. |
| 22018 | Invalid character value for cast specification | A character column in the result set was bound to a character C buffer, and the column contained a character for which there was no representation in the character set of the buffer. The C type was an exact or approximate numeric, a datetime, or an interval data type; the SQL type of the column was a character data type; and the value in the column was not a valid literal of the bound C type. |
| 24000 | Invalid cursor state | The *StatementHandle* was in an executed state but no result set was associated with the *StatementHandle*. |
| 40001 | Serialization failure | The transaction in which the fetch was executed was terminated to prevent deadlock. |
| 40003 | Statement completion unknown | The associated connection failed during the execution of this function, and the state of the transaction cannot be determined. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory that is required to support execution or completion of the function. |
| HY008 | Operation canceled | Asynchronous processing was enabled for the *StatementHandle*. The **SQLFetch** function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle*. Then the **SQLFetch** function was called again on the *StatementHandle*. Or, the **SQLFetch** function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle* from a different thread in a multithread application. |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. This asynchronous function was still executing when the **SQLFetch** function was called. (DM) **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** was called for the *StatementHandle* and returned SQL_PARAM_DATA_AVAILABLE. This function was called before data was retrieved for all streamed parameters. (DM) The specified *StatementHandle* was not in an executed state. The function was called without first calling **SQLExecDirect**, **SQLExecute** or a catalog function. (DM) An asynchronously executing function (not this one) was called for the *StatementHandle* and was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for the *StatementHandle* and returned SQL_NEED_DATA. This function was called before data was sent for all data-at-execution parameters or columns. (DM) **SQLFetch** was called for the *StatementHandle* after **SQLExtendedFetch** was called and before **SQLFreeStmt** with the SQL_CLOSE option was called. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY090 | Invalid string or buffer length | The SQL_ATTR_USE_BOOKMARK statement attribute was set to SQL_UB_VARIABLE, and column 0 was bound to a buffer whose length was not equal to the maximum length for the bookmark for this result set. (This length is available in the SQL_DESC_OCTET_LENGTH field of the IRD and can be obtained by calling **SQLDescribeCol**, **SQLColAttribute**, or **SQLGetDescField**.) |
| HY107 | Row value out of range | The value specified with the SQL_ATTR_CURSOR_TYPE statement attribute was SQL_CURSOR_KEYSET_DRIVEN, but the value specified with the SQL_ATTR_KEYSET_SIZE statement attribute was greater than 0 and less than the value specified with the SQL_ATTR_ROW_ARRAY_SIZE statement attribute. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see [SQLEndTran Function](sqlendtran-function). |
| HYC00 | Optional feature not implemented | The driver or data source does not support the conversion specified by the combination of the *TargetType* in **SQLBindCol** and the SQL data type of the corresponding column. |
| HYT00 | Timeout expired | The query timeout period expired before the data source returned the requested result set. The timeout period is set through SQLSetStmtAttr, SQL_ATTR_QUERY_TIMEOUT. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL_ATTR_CONNECTION_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver associated with the *StatementHandle* does not support the function. |
| IM017 | Polling is disabled in asynchronous notification mode | Whenever the notification model is used, polling is disabled. |
| IM018 | **SQLCompleteAsync** has not been called to complete the previous asynchronous operation on this handle. | If the previous function call on the handle returns SQL_STILL_EXECUTING and if notification mode is enabled, **SQLCompleteAsync** must be called on the handle to do post-processing and complete the operation. |

### Argument rules

- **SQLFetch** can be called only while a result set exists: that is, after a call that creates a result set and before the cursor over that result set is closed.
- If no columns are bound, **SQLFetch** returns no data but does move the block cursor forward.
- When the result set is created, the cursor is positioned before the start of the result set. **SQLFetch** fetches the next rowset. It is equivalent to calling **SQLFetchScroll** with *FetchOrientation* set to SQL_FETCH_NEXT.
- `24000` (invalid cursor state): the *StatementHandle* was in an executed state but no result set was associated with the *StatementHandle*.
- `HY010` (function sequence error, (DM)): the specified *StatementHandle* was not in an executed state; the function was called without first calling **SQLExecDirect**, **SQLExecute**, or a catalog function.

## Scenarios

Added by this fixture commit, appended to the end of the `Fetch` domain list
after `close_cursor_then_fetch` (and therefore at the end of the catalog, so the
capture order is insertion-only):

- `fetch_before_exec_direct` (flex / portable) — connect, allocate a
  statement, and call `SQLFetch` without executing anything. Captures the
  function-sequence error the host must raise itself.
- `fetch_empty_result_set` (flex / portable) — `SQLExecDirect` a well-formed
  select that matches no rows, then `SQLFetch`. Captures `SQL_NO_DATA` for the
  first fetch past the end of an empty result set. The exact SQL is
  `select customer_id from customers where 1 = 0` (asserted step `exec_direct`).

Added by the Phase 2 executed-no-result fixture commit, appended to the very
end of the `Fetch` domain list after the Phase 9 block (the catalog order stays
insertion-only):

- `fetch_executed_no_result` (flex / portable) — `SetupWithStatement`, then
  `SQLExecDirect(stmt, "set nocount on")` (a successful non-query with no result
  set), then `SQLFetch(stmt)`. Captures `SQL_ERROR` / `24000`. This mirrors the
  Phase 9 `fetch_scroll_executed_no_result` scenario. (`get_data_executed_no_result`
  is the SQLGetData counterpart; see `sql-get-data.md`.)

Added by the bound-column ARD interval override spec revision (host-local, no
capture; see the Replay plan):

- `fetch_bound_interval_uses_ard_precision` (host-local) — bind an interval
  column with `SQLBindCol` (`SQL_C_DEFAULT`, resolved from the interval SQL type
  to the matching interval C target as in the `SQLGetData` test) and set the ARD
  `SQL_DESC_DATETIME_INTERVAL_PRECISION`/`SQL_DESC_PRECISION` overrides, then
  `SQLFetch`; proves the ARD overrides govern bound-column interval conversion
  (`DEF-2026-12-23-sqlfetch-bound-interval-ard-precision`). Leading precision 1
  rejects `INTERVAL '123' YEAR(3)` with `SQL_ERROR`/`22015`; leading precision 3
  succeeds with the value 123; seconds precision 2 returns
  `INTERVAL '59.163' SECOND(3)` with `SQL_SUCCESS_WITH_INFO`/`01S07` and 160 000
  000 nanoseconds. Host-local test in `test-harness/tests/statement_fetch.rs`,
  mirroring `get_data_default_interval_uses_ard_precision` in
  `test-harness/tests/statement_get_data.rs`; mock queries
  `select 'INTERVAL ''123'' YEAR(3)' as iv_col` and
  `select 'INTERVAL ''59.163'' SECOND(3)' as iv_sec`.

Already in the catalog and covered by this function:

- `fetch_until_end` (flex / portable) — executes
  `select customer_id from customers order by customer_id`, then fetches until
  the cursor passes the end. This is the row-count oracle for the mock: the
  capture has **six successful fetches** (`fetch_1` through `fetch_6`, all
  `SQL_SUCCESS`) followed by **one `SQL_NO_DATA`** (`fetch_7`). The fixture has
  six customers, so the sidecar must return exactly six rows for this query.
- `fetch_before_execute` (flex / portable) — `SQLPrepare` then `SQLFetch`
  without `SQLExecute`; captures `SQL_ERROR` / `HY010`. It stays pending on
  `SQLPrepare`, not on `SQLFetch`.
- `free_handle_stmt_with_open_cursor` (flex / portable, statement domain) —
  execute, fetch one row, then `SQLFreeHandle(SQL_HANDLE_STMT)`. The fetch step
  is `SQL_SUCCESS`; the scenario becomes replayable once `SQLFetch` is mapped
  because its other calls are already mapped.
- `free_stmt_close_with_open_cursor` (flex / portable, statement domain) —
  execute, fetch one row, then `SQLFreeStmt(SQL_CLOSE)`; stays pending on
  `SQLFreeStmt`.
- `get_data_by_column`, `get_data_truncation` (flex / portable) — fetch one row
  then `SQLGetData`; stay pending on `SQLGetData`.
- `close_cursor_then_fetch` (flex / portable) — execute, fetch, close the
  cursor, then fetch again; stays pending on `SQLCloseCursor`.

Do not add `SQLGetData`, `SQLBindCol`, `SQLNumResultCols`, or `SQLFreeStmt`
scenarios in this slice.

## Expected outcomes

From `test-data/expected/function-baselines.json` (828 scenarios; this table
lists only this function's scenarios, plus the host-local
`fetch_bound_interval_uses_ard_precision` test which has no capture row).
Only assert steps are asserted; `role: "setup"` steps are skipped by the
matcher. Steps belonging to other functions are listed once to show the
sequence; their behavior is specified by those functions' specs.

| Scenario | Step id | Call | Return | SQLSTATE | Match |
|---|---|---|---|---|---|
| `fetch_until_end` | `exec_direct` | `SQLExecDirect(stmt, "select customer_id from customers order by customer_id")` | `SQL_SUCCESS` | — | return |
| `fetch_until_end` | `fetch_1` .. `fetch_6` | `SQLFetch(stmt)` (six steps) | `SQL_SUCCESS` | — | return |
| `fetch_until_end` | `fetch_7` | `SQLFetch(stmt)` | `SQL_NO_DATA` | — | return |
| `fetch_before_execute` | `prepare` | `SQLPrepare(stmt, "select customer_id from customers order by customer_id")` | `SQL_SUCCESS` | — | return |
| `fetch_before_execute` | `fetch` | `SQLFetch(stmt)` | `SQL_ERROR` | `HY010` | return |
| `fetch_before_exec_direct` | `fetch` | `SQLFetch(stmt)` | `SQL_ERROR` | `HY010` | return |
| `fetch_empty_result_set` | `exec_direct` | `SQLExecDirect(stmt, "select customer_id from customers where 1 = 0")` | `SQL_SUCCESS` | — | return |
| `fetch_empty_result_set` | `fetch` | `SQLFetch(stmt)` | `SQL_NO_DATA` | — | return |
| `free_handle_stmt_with_open_cursor` | `exec_direct` | `SQLExecDirect(stmt, "select customer_id, name from customers order by customer_id")` | `SQL_SUCCESS` | — | return |
| `free_handle_stmt_with_open_cursor` | `fetch` | `SQLFetch(stmt)` | `SQL_SUCCESS` | — | return |
| `free_handle_stmt_with_open_cursor` | `free_stmt_stmt` | `SQLFreeHandle(SQL_HANDLE_STMT, stmt)` | `SQL_SUCCESS` | — | return |
| `free_stmt_close_with_open_cursor` | `exec_direct` | `SQLExecDirect(stmt, "select customer_id from customers order by customer_id")` | `SQL_SUCCESS` | — | return |
| `free_stmt_close_with_open_cursor` | `fetch` | `SQLFetch(stmt)` | `SQL_SUCCESS` | — | return |
| `free_stmt_close_with_open_cursor` | `free_stmt_SQL_CLOSE` | `SQLFreeStmt(stmt, SQL_CLOSE)` | `SQL_SUCCESS` | — | return |
| `get_data_by_column` | `fetch` | `SQLFetch(stmt)` | `SQL_SUCCESS` | — | return |
| `get_data_by_column` | `get_data` | `SQLGetData(stmt, 1, SQL_C_CHAR, 64)` | `SQL_SUCCESS` | — | return |
| `get_data_truncation` | `fetch` | `SQLFetch(stmt)` | `SQL_SUCCESS` | — | return |
| `get_data_truncation` | `get_data` | `SQLGetData(stmt, 1, SQL_C_CHAR, 3)` | `SQL_SUCCESS_WITH_INFO` | `01004` | return, sql_state |
| `get_data_truncation` | `get_data_2` | `SQLGetData(stmt, 1, SQL_C_CHAR, 64)` | `SQL_SUCCESS` | — | return |
| `close_cursor_then_fetch` | `fetch` | `SQLFetch(stmt)` | `SQL_SUCCESS` | — | return |
| `close_cursor_then_fetch` | `close_cursor` | `SQLCloseCursor(stmt)` | `SQL_SUCCESS` | — | return |
| `close_cursor_then_fetch` | `fetch_2` | `SQLFetch(stmt)` | `SQL_ERROR` | `HY010` | return |
| `fetch_executed_no_result` | `exec_direct` | `SQLExecDirect(stmt, "set nocount on")` | `SQL_SUCCESS` | — | return |
| `fetch_executed_no_result` | `fetch` | `SQLFetch(stmt)` | `SQL_ERROR` | `24000` | return, sql_state |
| `fetch_bound_interval_uses_ard_precision` | — | `SQLBindCol` interval column, ARD `SQL_DESC_DATETIME_INTERVAL_PRECISION` 1, `SQLFetch` | `SQL_ERROR` | `22015` | host-local (no capture) |
| `fetch_bound_interval_uses_ard_precision` | — | same with ARD precision 3, `SQLFetch` | `SQL_SUCCESS`; value 123 | — | host-local (no capture) |
| `fetch_bound_interval_uses_ard_precision` | — | `SQLBindCol` second column, ARD `SQL_DESC_PRECISION` 2, `SQLFetch` | `SQL_SUCCESS_WITH_INFO` | `01S07` | host-local (no capture) |

Captured detail the coder needs:

- `fetch_before_exec_direct` step `fetch` has args
  `{handle: "stmt", diagnostic: "first"}`. The `diagnostic` key is added by the
  capture helper whenever an error produced diagnostics; the match list stays
  `["return"]`, so the replay asserts the return code only. The captured
  SQLSTATE `HY010` is recorded in the JSON and reported here.
- `fetch_before_exec_direct` and `fetch_before_execute` both capture the
  message `[Microsoft][ODBC Driver Manager] Function sequence error`. This is a
  Driver Manager message; the reference marks `HY010` for a non-executed
  statement as (DM). The scenarios are still `flex / portable` because the host
  must enforce the same rule for direct-FFI callers. The capture tool's origin
  heuristic labels the step `origin: "driver"` because it infers origin from
  the SQLSTATE, not the message (same limitation as `exec_direct_null_sql`).
- `fetch_empty_result_set` step `fetch` has no diagnostics and no SQLSTATE;
  `SQL_NO_DATA` is the expected outcome for an empty result set, per the
  reference.
- Every scenario's `connect` setup step returns `SQL_SUCCESS_WITH_INFO` with
  the SQL Server `01000` informational records (changed database/language); it
  is `role: "setup"` and matched only on `return`. No message text or native
  error is asserted.
- `fetch_until_end` proves cursor advancement: six successes then
  `SQL_NO_DATA`, with no bound columns. The mock sidecar must model the same
  cursor position. Its current `Fetch` reply is `success = false`, `HY010`,
  `"not implemented"`, and its `ExecDirect` reply carries an empty `RowSet`; the
  coder replaces both for this query. The mock must return six rows for
  `select customer_id from customers order by customer_id` and zero rows for
  `select customer_id from customers where 1 = 0`. The mock's `FAIL` substring
  hook is not triggered by either query.
- `fetch_executed_no_result` step `fetch` has args
  `{handle: "stmt", diagnostic: "first"}` and captures
  `SQL_ERROR` / `24000` (native error 0, SQL Server driver message
  "Invalid cursor state"); it matches `["return", "sql_state"]`. The
  `exec_direct` step for `set nocount on` is `SQL_SUCCESS` (non-query, no
  result set). The mock already answers `set nocount on` with a successful
  non-query and no result/page, so only the host cursor-state rule changes.

## Replay plan

- `DriverApi` methods needed:
  - `fetch(stmt)` — the new mapping for capture call `SQLFetch`. The step has
    no distinguishing arguments beyond the statement handle (a `diagnostic`
    key may appear on error steps; it selects the diagnostic record used for
    the captured SQLSTATE, not a call argument).
  - Existing mappings already used by the four post-implementation green
    scenarios: `alloc_handle`, `set_env_attr`, `driver_connect`, `exec_direct`,
    and `free_handle`. `SQLFetch` is the only missing call in them.
- Replay test location and scenario filter: the coverage test
  `function_baselines_replay_against_the_mock` in
  `test-harness/tests/function_baseline_replay.rs` drives
  `function_baseline_replay::replay_document` over the checked-in baselines against the mock
  sidecar; the harness CLI runs the whole replay with `--replay`, and a focused
  conformance test can call `function_baseline_replay::replay_scenario` for one scenario.
- `PENDING_REPLAY` entries this spec adds or removes: **none**. The replay
  runner has no mapping for `SQLFetch`, so both new flex/portable scenarios
  are auto-pending via `classify_scenario`; no explicit entry is needed until a
  mapping exists but deviates from the capture. The three existing explicit
  entries (`set_env_attr_invalid_attribute`,
  `connect_empty_connection_string`, `diag_rec_iteration`) are untouched.
  `replayable_scenarios_are_the_expected_set` is not edited by this fixture
  commit.
- Assertions: `step_matches` over the steps above (only the fields named by
  each step's `match` list; setup steps skipped).
- Fixture-commit totals against the mock: **16 passed, 33 pending, 0 failed**
  (49 policy-admitted scenarios = 16 replayable + 30 auto-pending + 3 explicit
  `PENDING_REPLAY`). This is unchanged from the pre-capture classification
  because both new scenarios are auto-pending on `SQLFetch`.

Per-scenario outcome after the coder implements `SQLFetch` and the mock models
the two queries:

| Scenario | Classification | Fixture commit | After `SQLFetch` lands |
|---|---|---|---|
| `fetch_until_end` | flex / portable | auto-pending on `SQLFetch` | **green**; enters the golden set |
| `free_handle_stmt_with_open_cursor` | flex / portable | auto-pending on `SQLFetch` | **green**; enters the golden set |
| `fetch_before_exec_direct` | flex / portable | auto-pending on `SQLFetch` | **green**; enters the golden set |
| `fetch_empty_result_set` | flex / portable | auto-pending on `SQLFetch` | **green**; enters the golden set |
| `fetch_before_execute` | flex / portable | auto-pending on `SQLFetch`/`SQLPrepare` | pending on `SQLPrepare` |
| `free_stmt_close_with_open_cursor` | flex / portable | auto-pending on `SQLFetch`/`SQLFreeStmt` | pending on `SQLFreeStmt` |
| `get_data_by_column` | flex / portable | auto-pending on `SQLFetch`/`SQLGetData` | pending on `SQLGetData` |
| `get_data_truncation` | flex / portable | auto-pending on `SQLFetch`/`SQLGetData` | pending on `SQLGetData` |
| `close_cursor_then_fetch` | flex / portable | auto-pending on `SQLFetch`/`SQLCloseCursor` | pending on `SQLCloseCursor` |

Post-implementation expectation: the golden set grows from **16 to 20** by
adding exactly `fetch_until_end`, `free_handle_stmt_with_open_cursor`,
`fetch_before_exec_direct`, and `fetch_empty_result_set` (sorted list in
`replayable_scenarios_are_the_expected_set`). The run becomes **20 passed,
29 pending, 0 failed**. `fetch_before_execute` stays pending on `SQLPrepare`.
If the mock does not return six rows (or zero for the empty query), or the host
does not return `HY010` for the never-executed statement, those scenarios must
not be added to the golden list; they go to `PENDING_REPLAY` with the deviation
reason and a `docs/archive/deferred.md` entry instead.

### Phase 2 executed-no-result fixture commit (this commit)

- `DriverApi` methods needed: none new. `exec_direct` and `fetch` are already
  mapped, so the replay runner replays `fetch_executed_no_result` immediately
  (and it is red against today's host).
- Fixture commit: `fetch_executed_no_result` is added to the explicit
  `PENDING_REPLAY` table with the reason "host conflates never-executed and
  executed-without-result (await implementation)". The golden list
  (`replayable_scenarios_are_the_expected_set`) is unchanged. Today's host
  returns `HY010` where the capture and the reference require `24000`.
- Implementation commit: remove that `PENDING_REPLAY` entry together with
  `get_data_executed_no_result` (the SQLGetData counterpart) and add both
  scenarios to the golden list. Expected run: 2 fewer pending, 2 more passed;
  the staleness test names either entry if it is left behind.
- Per-scenario outcome:

| Scenario | Classification | Fixture commit | After the 24000 fix |
|---|---|---|---|
| `fetch_executed_no_result` | flex / portable | explicit `PENDING_REPLAY` (host returns `HY010`) | **green**; enters the golden set |

### Bound-column ARD interval override (`DEF-2026-12-23-sqlfetch-bound-interval-ard-precision`)

- Host-local test only: `fetch_bound_interval_uses_ard_precision` in
  `test-harness/tests/statement_fetch.rs` (mock sidecar). There is no
  `ScenarioDefinition`, no `REQUIRED_SCENARIOS` name, no baseline capture and no
  `test-data/expected` change; nothing is replayed, so the scenario has no
  golden-list or `PENDING_REPLAY` entry. This spec revision adds or removes no
  `PENDING_REPLAY` entry and does not change `replayable_scenarios_are_the_expected_set`.
- `DriverApi` methods needed: none new (the test calls `SQLBindCol`,
  `SQLSetDescField`, `SQLFetch`, and `SQLGetData` through the SDK directly).
- Fixture commit: the test is red against today's host, which converts bound
  interval columns with the defaults 2/6 instead of the ARD overrides; green
  once the coder reads the ARD `SQL_DESC_DATETIME_INTERVAL_PRECISION`/
  `SQL_DESC_PRECISION` overrides in the bound-column conversion path, matching
  the `SQLGetData` `SQL_ARD_TYPE`/`SQL_C_DEFAULT` path. Expected outcome: the
  three `fetch_bound_interval_uses_ard_precision` rows in Expected outcomes.

## Conflicts / pending

- **No reference-vs-capture conflict.** The reference's `HY010` for a
  not-executed statement and `SQL_NO_DATA` for a fetch past the end both match
  the captures. The `HY010` capture is DM-origin text, adopted deliberately by
  the host for direct-FFI callers (the reason the scenario is portable, not
  dm); this follows the precedent recorded for `exec_direct_null_sql`.
- **Executed without a result set is `24000`, not `HY010`.** The reference's
  `24000` row ("in an executed state but no result set") and the
  `fetch_executed_no_result` capture agree; the `HY010` row is the
  never-executed case (`fetch_before_exec_direct`) and the
  prepared-not-executed case (`fetch_before_execute`). The host must
  distinguish them once implemented; no deferred entry is needed.
- **Data retrieval is not part of this slice.** `SQLFetch` advances the cursor
  but no data can be read until `SQLBindCol` and `SQLGetData` land; no binding
  or column-read step is added. `get_data_by_column` and `get_data_truncation`
  remain pending on `SQLGetData`.
- **Out-of-phase implementation.** The user asked for `SQLFetch` before
  `SQLFreeStmt`, `SQLPrepare`, `SQLExecute`, and the Phase 1 metadata
  functions. Consequences: `fetch_before_execute` cannot replay this phase
  (pending on `SQLPrepare`), and the function-sequence check must handle both
  "never executed" (`fetch_before_exec_direct`) and "prepared but not executed"
  (`fetch_before_execute`) statements.
- **No timeout/cancel test.** Statement requests serialize on the environment
  transport; per-request deadlines and cancellation remain deferred to #1
  (ADR 0002).
