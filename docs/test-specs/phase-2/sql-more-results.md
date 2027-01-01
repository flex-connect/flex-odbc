# SQLMoreResults (Phase 2)

This spec covers `SQLMoreResults`: stepping through a batch of two result sets
(direct and prepared), a row-count-only intermediate DML, a zero-row searched
DML, exhausting the batch, discarding the current set with unfetched rows, and
discarding every remaining result set with `SQLCloseCursor` /
`SQLFreeStmt(SQL_CLOSE)`. It also pins the batch's interaction with
`SQLNumResultCols`, `SQLDescribeCol`, `SQLFetch`, `SQLGetData`, `SQLRowCount`,
and `SQLExecute`.

The behavior was captured from `odbc32.dll` (the Windows Driver Manager)
against the SQL Server driver selected by the baseline tool. The fixture adds
fifteen scenarios at the end of the `Statement` domain list.

`SQLMoreResults` is not exported yet. Every flex/portable scenario below is
pending on the unlanded entrypoint (the replay classifier reports an automatic
pending for `SQLMoreResults` until it is mapped) except
`more_results_zero_row_searched_dml`, which also carries an explicit
`PENDING_REPLAY` entry for the reference deviation recorded in
`docs/archive/deferred.md`.

## Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlmoreresults-function?view=sql-server-ver17
- Related:
  [SQLCloseCursor](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlclosecursor-function?view=sql-server-ver17),
  [SQLFreeStmt](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlfreestmt-function?view=sql-server-ver17),
  [SQLRowCount](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlrowcount-function?view=sql-server-ver17)

Signature:

```c
SQLRETURN SQLMoreResults(SQLHSTMT StatementHandle);
```

`StatementHandle` is the only argument.

## Reference digest

Verbatim from the page above (fetched once for this fixture commit). Do not
paraphrase.

### Returns

SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_STILL\_EXECUTING, SQL\_NO\_DATA,
SQL\_ERROR, SQL\_INVALID\_HANDLE, OR SQL\_PARAM\_DATA\_AVAILABLE.

### SQLSTATE

When **SQLMoreResults** returns SQL\_ERROR or SQL\_SUCCESS\_WITH\_INFO, an
associated SQLSTATE value can be obtained by calling **SQLGetDiagRec** with a
*HandleType* of SQL\_HANDLE\_STMT and a *Handle* of *StatementHandle*. The
following table lists the SQLSTATE values commonly returned by
**SQLMoreResults** and explains each one in the context of this function; the
notation "(DM)" precedes the descriptions of SQLSTATEs returned by the Driver
Manager. The return code associated with each SQLSTATE value is SQL\_ERROR,
unless noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 01S02 | Option value has changed | The value of a statement attribute changed as the batch was being processed. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| 40001 | Serialization failure | The transaction was rolled back due to a resource deadlock with another transaction. |
| 40003 | Statement completion unknown | The associated connection failed during the execution of this function and the state of the transaction cannot be determined. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
| HY008 | Operation canceled | Asynchronous processing was enabled for the *StatementHandle*. The **SQLMoreResults** function was called and, before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle*. Then the **SQLMoreResults** function was called again on the *StatementHandle*. The **SQLMoreResults** function was called and, before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle* from a different thread in a multithread application. |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. This asynchronous function was still executing when the **SQLMoreResults** function was called. (DM) An asynchronously executing function (not this one) was called for the *StatementHandle* and was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for the *StatementHandle* and returned SQL\_NEED\_DATA. This function was called before data was sent for all data-at-execution parameters or columns. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see [SQLEndTran Function](sqlendtran-function). |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL\_ATTR\_CONNECTION\_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver associated with the *StatementHandle* does not support the function. |
| IM017 | Polling is disabled in asynchronous notification mode | Whenever the notification model is used, polling is disabled. |
| IM018 | **SQLCompleteAsync** has not been called to complete the previous asynchronous operation on this handle. | If the previous function call on the handle returns SQL\_STILL\_EXECUTING and if notification mode is enabled, **SQLCompleteAsync** must be called on the handle to do post-processing and complete the operation. |

### Argument rules

*StatementHandle* [Input] Statement handle.

### Comments

**SELECT** statements return result sets. **UPDATE**, **INSERT**, and
**DELETE** statements return a count of affected rows. If any of these
statements are batched, submitted with arrays of parameters (numbered in
increasing parameter order, in the order that they appear in the batch), or in
procedures, they can return multiple result sets or row counts.

After executing the batch, the application is positioned on the first result
set. The application can call **SQLBindCol**, **SQLBulkOperations**,
**SQLFetch**, **SQLGetData**, **SQLFetchScroll**, **SQLSetPos**, and all the
metadata functions, on the first or any subsequent result sets, just as it
would if there were just a single result set. Once it is done with the first
result set, the application calls **SQLMoreResults** to move to the next result
set. If another result set or count is available, **SQLMoreResults** returns
SQL\_SUCCESS and initializes the result set or count for additional processing.
If any row count-generating statements appear in between result set-generating
statements, they can be stepped over by calling **SQLMoreResults**. After
calling **SQLMoreResults** for **UPDATE**, **INSERT**, or **DELETE** statements,
an application can call **SQLRowCount**.

If there was a current result set with unfetched rows, **SQLMoreResults**
discards that result set and makes the next result set or count available. If
all results have been processed, **SQLMoreResults** returns SQL\_NO\_DATA. For
some drivers, output parameters and return values are not available until all
result sets and row counts have been processed. For such drivers, output
parameters and return values become available when **SQLMoreResults** returns
SQL\_NO\_DATA.

Any bindings that were established for the previous result set still remain
valid. If the column structures are different for this result set, then calling
**SQLFetch** or **SQLFetchScroll** may result in an error or truncation. To
prevent this, the application has to call **SQLBindCol** to explicitly rebind
as appropriate (or do so by setting descriptor fields). Alternatively, the
application can call **SQLFreeStmt** with an *Option* of SQL\_UNBIND to unbind
all the column buffers.

The values of statement attributes, such as cursor type, cursor concurrency,
keyset size, or maximum length, may change as the application navigates through
the batch by calls to **SQLMoreResults**. If this happens, **SQLMoreResults**
will return SQL\_SUCCESS\_WITH\_INFO and SQLSTATE 01S02 (Option value has
changed).

Calling **SQLCloseCursor**, or **SQLFreeStmt** with an *Option* of SQL\_CLOSE,
discards all the result sets and row counts that were available as a result of
the execution of the batch. The statement handle returns to either the allocated
or prepared state. Calling **SQLCancel** to cancel an asynchronously executing
function when a batch has been executed and the statement handle is in the
executed, cursor-positioned, or asynchronous state results in all the results
sets and row counts generated by the batch being discarded if the cancel call
was successful. The statement then returns to the prepared or allocated state.

If a batch of statements or a procedure mixes other SQL statements with
**SELECT**, **UPDATE**, **INSERT**, and **DELETE** statements, these other
statements do not affect **SQLMoreResults**.

If a searched update, insert, or delete statement in a batch of statements does
not affect any rows at the data source, **SQLMoreResults** returns
SQL\_SUCCESS. This is different from the case of a searched update, insert, or
delete statement that is executed through **SQLExecDirect**, **SQLExecute**, or
**SQLParamData**, which returns SQL\_NO\_DATA if it does not affect any rows at
the data source. If an application calls **SQLRowCount** to retrieve the row
count after a call to **SQLMoreResults** has not affected any rows,
**SQLRowCount** will return SQL\_NO\_DATA.

### Availability of Row Counts

When a batch contains multiple consecutive row count-generating statements, it
is possible that these row counts are rolled up into just one row count. When a
batch contains a combination of result set-generating and row count-generating
statements, row counts may or may not be available at all. The behavior of the
driver with respect to the availability of row counts is enumerated in the
SQL\_BATCH\_ROW\_COUNT information type available through a call to
**SQLGetInfo**.

## Batch shape and host behavior

The fixture uses two batches:

- Two result sets:
  `select customer_id, name from customers where customer_id <= 2 order by customer_id;`
  then
  `select order_id, customer_id, revenue from orders where order_id <= 1003 order by order_id`.
  The first set has two columns and two rows; the second has three columns and
  three rows, so metadata and row count differ across the step.
- A DML result between the same pair:
  `select ...; update customers set name = name where customer_id <= 3; select ...`
  for the row-count-only intermediate (the update writes each name back to
  itself, so the fixture is unchanged), and
  `update ... where 1 = 0` for the zero-row searched DML.

Host mapping per the architect's plan: `SQLMoreResults` sends
`MoreResultsRequest { connection_id, statement_id, max_rows }` and installs
the reply. A result-set reply carries `Result` plus the first bounded `Page`;
a row-count-only reply carries `affected_rows` / `affected_rows_unavailable`
with no `Result`/`Page`; `OperationStatus NO_DATA` means no more results. The
host discards the current set when it advances. A sidecar rejection is mapped
through `OperationResponse`. The reference lists `08S01` (communication link
failure) and `HYT01` (connection timeout); neither cross-process path is
observable in a SQL Server capture, so the driver maps a transport failure to
`SQL_ERROR`/`08S01` and a missed query deadline to `HYT00`, matching the other
statement operations.

## Scenarios

All scenarios are Phase 2 and flex/portable. Each is one behavior:

- `more_results_direct_two_result_sets` — `SQLExecDirect` a two-select batch,
  read set 1 (`SQLNumResultCols` 2, `SQLDescribeCol` customer_id, `SQLFetch`,
  `SQLGetData`, `SQLRowCount`), advance, read set 2 (3 columns, order_id,
  fetch 1001), then `SQL_NO_DATA` twice.
- `more_results_prepared_two_result_sets` — the same sequence through
  `SQLPrepare` + `SQLExecute`.
- `more_results_direct_discards_unfetched_set` — advance with set 1 entirely
  unfetched; proves the current set is discarded and set 2 is readable.
- `more_results_prepared_discards_unfetched_set` — the same through a prepared
  statement.
- `more_results_direct_row_count_only_intermediate` — advance onto the middle
  `UPDATE`, `SQLNumResultCols` 0, `SQLRowCount` 3, advance onto set 2.
- `more_results_zero_row_searched_dml` — advance onto a zero-row searched
  `UPDATE` (`SQL_SUCCESS`, not `SQL_NO_DATA`), then `SQLRowCount`, then set 2.
- `more_results_last_and_repeat_no_data` — after the last set,
  `SQLMoreResults` returns `SQL_NO_DATA` and stays there.
- `more_results_close_cursor_discards_prepared` — prepared batch,
  `SQLCloseCursor` discards the remaining sets; `SQLExecute` re-runs and set 2
  is reachable again.
- `more_results_free_stmt_close_discards_prepared` — the same with
  `SQLFreeStmt(SQL_CLOSE)`.
- `more_results_close_cursor_discards_direct` — direct batch, `SQLCloseCursor`
  discards the remaining sets; a new `SQLExecDirect` re-runs the batch.
- `more_results_free_stmt_close_discards_direct` — the same with
  `SQLFreeStmt(SQL_CLOSE)`.
- `more_results_idle_statement` — `SQLMoreResults` on a never-executed
  statement.
- `more_results_prepared_not_executed` — `SQLMoreResults` after `SQLPrepare`
  but before `SQLExecute`.
- `more_results_after_close_cursor_no_cursor` — `SQLMoreResults` after
  `SQLCloseCursor` discarded the batch.
- `more_results_execute_open_cursor` — after `SQLExecute`, `SQLMoreResults` moves
  to the second set while the cursor stays open; a second `SQLExecute` is
  `SQL_ERROR`/`24000`; `SQLCloseCursor` then drains the batch.

## Expected outcomes

From `test-data/expected/function-baselines.json`. Only a scenario's own
`role: "assert"` steps are matched; setup steps are skipped. The setup
`connect` step in every scenario returns `SQL_SUCCESS_WITH_INFO` with SQL
Server `01000` informational records and matches only `return`.

| Scenario | Step id | Call | Return | SQLSTATE | Match |
|---|---|---|---|---|---|
| `more_results_direct_two_result_sets` | `exec_direct` | `SQLExecDirect(stmt, two selects)` | `SQL_SUCCESS` | — | return |
| | `num_result_cols` / `_2` | `SQLNumResultCols(stmt)` set 1 / set 2 | `SQL_SUCCESS` | — | return, result (2 / 3 columns) |
| | `describe_col` / `_2` | `SQLDescribeCol(stmt, 1)` set 1 / set 2 | `SQL_SUCCESS` | — | return, result (`customer_id` / `order_id`) |
| | `fetch` / `_2` | `SQLFetch(stmt)` set 1 / set 2 | `SQL_SUCCESS` | — | return |
| | `get_data` / `_2` | `SQLGetData(stmt, 1, SQL_C_CHAR, 64)` | `SQL_SUCCESS` | — | return, result (`1` / `1001`) |
| | `row_count` / `_2` | `SQLRowCount(stmt)` set 1 / set 2 | `SQL_SUCCESS` | — | return (`-1` / `-1`) |
| | `more_results` / `_2` / `_3` | set 2 / end / repeat | `SQL_SUCCESS` then `SQL_NO_DATA` / `SQL_NO_DATA` | — | return, sql_state |
| `more_results_prepared_two_result_sets` | `prepare` / `execute` | `SQLPrepare` + `SQLExecute` | `SQL_SUCCESS` | — | return (execute: return, sql_state) |
| | remaining steps | same reads and advances as the direct scenario | as above | — | as above |
| `more_results_direct_discards_unfetched_set` | `exec_direct` | two-select batch, no fetch | `SQL_SUCCESS` | — | return |
| | `more_results` | advance with set 1 unfetched | `SQL_SUCCESS` | — | return, sql_state |
| | `num_result_cols` / `describe_col` | set 2 metadata | `SQL_SUCCESS` | — | return (result: 3 columns, `revenue`) |
| | `fetch` / `get_data` | set 2 first row | `SQL_SUCCESS` | — | return (result: `1001`) |
| | `more_results_2` | end | `SQL_NO_DATA` | — | return, sql_state |
| `more_results_prepared_discards_unfetched_set` | `prepare` / `execute` / `more_results` | prepared variant of the discard | `SQL_SUCCESS` | — | return (more_results: return, sql_state) |
| `more_results_direct_row_count_only_intermediate` | `exec_direct` | select/update/select batch | `SQL_SUCCESS` | — | return |
| | `more_results` | onto the `UPDATE` | `SQL_SUCCESS` | — | return, sql_state |
| | `num_result_cols_2` | row-count-only result | `SQL_SUCCESS` | — | return, result (0 columns) |
| | `row_count` | after the intermediate DML | `SQL_SUCCESS` | — | return, result (3) |
| | `more_results_2` | onto the final select | `SQL_SUCCESS` | — | return, sql_state |
| | `more_results_3` | end | `SQL_NO_DATA` | — | return, sql_state |
| `more_results_zero_row_searched_dml` | `more_results` | onto zero-row searched `UPDATE` | `SQL_SUCCESS` | — | return, sql_state |
| | `num_result_cols_2` | row-count-only result | `SQL_SUCCESS` | — | return, result (0 columns) |
| | `row_count` | after the zero-row DML | `SQL_SUCCESS` (capture; reference expects `SQL_NO_DATA`) | — | return, sql_state, result (0) |
| | `more_results_2` | onto the final select | `SQL_SUCCESS` | — | return, sql_state |
| | `more_results_3` | end | `SQL_NO_DATA` | — | return, sql_state |
| `more_results_last_and_repeat_no_data` | `more_results` | onto set 2 | `SQL_SUCCESS` | — | return, sql_state |
| | `more_results_2` / `_3` | end / repeat | `SQL_NO_DATA` | — | return, sql_state |
| `more_results_close_cursor_discards_prepared` | `execute` / `close_cursor` / `execute_2` | execute, close, re-execute | `SQL_SUCCESS` | — | return (execute steps: return, sql_state) |
| | `num_result_cols` / `_2` | before / after re-execute | `SQL_SUCCESS` | — | return (result: 2 columns) |
| | `more_results` / `num_result_cols_3` / `more_results_2` | set 2 / end | `SQL_SUCCESS` / `SQL_NO_DATA` | — | return (more_results: return, sql_state; result: 3 columns) |
| `more_results_free_stmt_close_discards_prepared` | `free_stmt_SQL_CLOSE` | close via `SQLFreeStmt` | `SQL_SUCCESS` | — | return |
| | remaining steps | re-execute and advance as above | as above | — | as above |
| `more_results_close_cursor_discards_direct` | `close_cursor` / `exec_direct_2` | close, re-execute | `SQL_SUCCESS` | — | return (close: return, sql_state) |
| | remaining steps | read set 1, advance to set 2, end | as above | — | as above |
| `more_results_free_stmt_close_discards_direct` | `free_stmt_SQL_CLOSE` / `exec_direct_2` | close, re-execute | `SQL_SUCCESS` | — | return |
| | remaining steps | as above | as above | — | as above |
| `more_results_idle_statement` | `more_results` | never executed | `SQL_NO_DATA` | — | return, sql_state |
| `more_results_prepared_not_executed` | `prepare` | `SQLPrepare` batch | `SQL_SUCCESS` | — | return |
| | `more_results` | prepared, not executed | `SQL_NO_DATA` | — | return, sql_state |
| `more_results_after_close_cursor_no_cursor` | `close_cursor` | discard the batch | `SQL_SUCCESS` | — | return, sql_state |
| | `more_results` | after the discard | `SQL_NO_DATA` | — | return, sql_state |
| `more_results_execute_open_cursor` | `execute` | first execute | `SQL_SUCCESS` | — | return, sql_state |
| | `more_results` | advance to set 2, cursor still open | `SQL_SUCCESS` | — | return, sql_state |
| | `execute_2` | second execute with the cursor open | `SQL_ERROR` | `24000` | return, sql_state |
| | `close_cursor` | drain | `SQL_SUCCESS` | — | return, sql_state |

Captured (unmatched) detail:

- The `24000` step records `[Microsoft][ODBC SQL Server Driver]Invalid cursor
  state`, native error 0, `origin: "driver"`; the message is advisory.
- `SQL_NO_DATA` steps record no diagnostic (`sqlState` absent), so the match on
  `sql_state` pins "no diagnostic".
- The legacy SQL Server driver returns `SQL_NO_DATA`, not a state error, for an
  idle statement, a prepared-but-not-executed statement, and a statement whose
  batch was discarded by `SQLCloseCursor`. The reference is silent on these
  states (it only says `SQL_NO_DATA` means all results were processed), so the
  capture is the oracle.

## Replay plan

- `DriverApi` methods needed: one `more_results(stmt)`, returning the raw
  `SQLRETURN`. The coder adds it to the trait, the DLL/linked implementation,
  and the `execute_step` arm in
  `test-harness/src/function_baseline_replay.rs`, resolving the `handle`
  argument through `ReplayState::handle`. Version 1 protocol dispatch gains the
  `MoreResultsRequest` / `OperationResponse` path and the host export.
- Replay test location and scenario filter: the golden replay in
  `test-harness/tests/function_baseline_replay.rs`
  (`function_baselines_replay_against_the_mock`) drives
  `function_baseline_replay::replay_document` against the mock sidecar; the
  harness CLI runs the same set with `--replay`. `SQLMoreResults` is added to
  the fixture's `KNOWN_CALLS` now (so `catalog_calls_are_known` accepts the
  capture) and moves to `SUPPORTED_CALLS` when the entrypoint and mock handler
  land.
- `PENDING_REPLAY` entries this spec adds or removes: it adds
  `more_results_zero_row_searched_dml` with the reason
  "after SQLMoreResults positions on a zero-row intermediate searched DML,
  SQLSRV32 reports SQLRowCount SQL_SUCCESS/0; the reference says SQL_NO_DATA,
  which the host follows (docs/archive/deferred.md)". The coder keeps this entry when
  `SQLMoreResults` lands (the deviation remains); the host returns
  `SQL_NO_DATA` from `SQLRowCount` for that state and never matches the
  capture, so the scenario stays pending as the accepted capture deviation.
  The other fourteen scenarios are automatic pending on the unlanded
  `SQLMoreResults` mapping and move to the golden list when the entrypoint
  lands and they replay green.
- Assertions: `step_matches` over the steps above; setup steps are skipped.
- Golden totals: the replayable set is unchanged (all fifteen new scenarios
  are pending today). The catalog grows from **869 to 884** scenarios; explicit
  pending grows by one.

Per-scenario outcome:

| Scenario | Classification | Outcome |
|---|---|---|
| `more_results_direct_two_result_sets` | flex / portable | automatic pending until `SQLMoreResults` is mapped; then golden candidate. |
| `more_results_prepared_two_result_sets` | flex / portable | automatic pending until `SQLMoreResults` is mapped; then golden candidate. |
| `more_results_direct_discards_unfetched_set` | flex / portable | automatic pending until `SQLMoreResults` is mapped; then golden candidate. |
| `more_results_prepared_discards_unfetched_set` | flex / portable | automatic pending until `SQLMoreResults` is mapped; then golden candidate. |
| `more_results_direct_row_count_only_intermediate` | flex / portable | automatic pending until `SQLMoreResults` is mapped; then golden candidate. |
| `more_results_zero_row_searched_dml` | flex / portable | explicit `PENDING_REPLAY`: the captured `SQLRowCount` (`SQL_SUCCESS`/0) contradicts the reference (`SQL_NO_DATA`). |
| `more_results_last_and_repeat_no_data` | flex / portable | automatic pending until `SQLMoreResults` is mapped; then golden candidate. |
| `more_results_close_cursor_discards_prepared` | flex / portable | automatic pending until `SQLMoreResults` is mapped; then golden candidate. |
| `more_results_free_stmt_close_discards_prepared` | flex / portable | automatic pending until `SQLMoreResults` is mapped; then golden candidate. |
| `more_results_close_cursor_discards_direct` | flex / portable | automatic pending until `SQLMoreResults` is mapped; then golden candidate. |
| `more_results_free_stmt_close_discards_direct` | flex / portable | automatic pending until `SQLMoreResults` is mapped; then golden candidate. |
| `more_results_idle_statement` | flex / portable | automatic pending until `SQLMoreResults` is mapped; then golden candidate (`SQL_NO_DATA`). |
| `more_results_prepared_not_executed` | flex / portable | automatic pending until `SQLMoreResults` is mapped; then golden candidate (`SQL_NO_DATA`). |
| `more_results_after_close_cursor_no_cursor` | flex / portable | automatic pending until `SQLMoreResults` is mapped; then golden candidate (`SQL_NO_DATA`). |
| `more_results_execute_open_cursor` | flex / portable | automatic pending until `SQLMoreResults` is mapped; then golden candidate (second `SQLExecute` is `24000`). |

## Conflicts / pending

- **Zero-row intermediate `SQLRowCount` is a reference deviation.** The
  capture returns `SQL_SUCCESS`/0 where the reference says `SQL_NO_DATA`; it is
  recorded in `docs/archive/deferred.md` and the scenario stays in `PENDING_REPLAY`.
  The host follows the reference. The `SQLMoreResults` return for the same
  result (`SQL_SUCCESS`, not `SQL_NO_DATA`) matches the reference.
- **Idle, prepared-not-executed, and after-close states are `SQL_NO_DATA`.**
  The capture does not produce `HY010` for any of them; the reference has no
  SQLSTATE rule for these states (its `HY010` rows are async/data-at-execution
  cases), so the capture is the oracle. The host must return `SQL_NO_DATA`,
  including for direct-FFI callers. This supersedes the plan's initial
  "state error" assumption.
- **Row counts are driver-defined availability.** The reference leaves whether
  intermediate DML row counts are available to `SQL_BATCH_ROW_COUNT`; the
  capture reports the single `UPDATE` individually (`SQL_SUCCESS`, count 3),
  and the fixture pins it. The mock/sidecar must reproduce that for replay.
- **No timeout/cancel scenario.** The reference lists `08S01` and `HYT01`; the
  driver's cross-process mapping is `08S01` for a transport failure and `HYT00`
  for a missed query deadline. No SQL Server capture can observe either, so
  none is invented; the timeout/cancel tests remain pending on #1 (ADR 0002,
  Definition of Done item 10).
- **No static-cursor batch scenarios.** Scoped out per the architect; the
  forward-only default batch behavior is what all fifteen scenarios exercise.
