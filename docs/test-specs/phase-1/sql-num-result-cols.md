# SQLNumResultCols (Phase 1)

This spec covers `SQLNumResultCols`, the first Phase 1 metadata function
(ADR 0003 section 6, Sequencing step 2). It reads the statement's implementation
row descriptor (IRD) and reports its record count; it does not cross the
transport. Most behavior is captured from `odbc32.dll` (the Windows Driver
Manager) against the SQL Server driver (`SQLSRV32.DLL` 10.00.26100, DBMS
16.00.4245); the fixture adds the Phase 1 scenarios below and widens the two
original happy paths to assert the captured column count.
`num_result_cols_null_output_direct` is a host-policy expectation (origin
`host`, no ODBC call) because the reference is silent on a null `ColumnCountPtr`
and both the Driver Manager and the SQL Server drivers return `SQL_SUCCESS`.

## Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlnumresultcols-function?view=sql-server-ver17
- Related: [SQLDescribeCol](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqldescribecol-function?view=sql-server-ver17),
  [SQLColAttribute](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlcolattribute-function?view=sql-server-ver17),
  [SQLCloseCursor](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlclosecursor-function?view=sql-server-ver17),
  [SQLFreeStmt](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlfreestmt-function?view=sql-server-ver17)

## Reference digest
Verbatim from the page above. Do not paraphrase.

### Syntax
```c
SQLRETURN SQLNumResultCols(
     SQLHSTMT        StatementHandle,
     SQLSMALLINT *   ColumnCountPtr);
```

### Arguments
*StatementHandle* [Input] Statement handle.

*ColumnCountPtr* [Output] Pointer to a buffer in which to return the number of columns in the result set. This count does not include a bound bookmark column.

### Returns
SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_STILL_EXECUTING, SQL_ERROR, or SQL_INVALID_HANDLE.

### SQLSTATE
When **SQLNumResultCols** returns SQL_ERROR or SQL_SUCCESS_WITH_INFO, an associated SQLSTATE value can be obtained by calling **SQLGetDiagRec** with a *HandleType* of SQL_HANDLE_STMT and a *Handle* of *StatementHandle*. The following table lists the SQLSTATE values commonly returned by **SQLNumResultCols** and explains each one in the context of this function; the notation "(DM)" precedes the descriptions of SQLSTATEs returned by the Driver Manager. The return code associated with each SQLSTATE value is SQL_ERROR, unless noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
| HY008 | Operation canceled | Asynchronous processing was enabled for the *StatementHandle*. The function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle*; the function was then called again on the *StatementHandle*. The function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle* from a different thread in a multithread application. |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. This asynchronous function was still executing when the **SQLNumResultsCols** function was called. (DM) **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** was called for the *StatementHandle* and returned SQL_PARAM_DATA_AVAILABLE. This function was called before data was retrieved for all streamed parameters. (DM) The function was called prior to calling **SQLPrepare** or **SQLExecDirect** for the *StatementHandle*. (DM) An asynchronously executing function (not this one) was called for the *StatementHandle* and was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for the *StatementHandle* and returned SQL_NEED_DATA. This function was called before data was sent for all data-at-execution parameters or columns. See [SQLPrepare Function](sqlprepare-function) for details on when a statement handle can be freed. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see [SQLEndTran Function](sqlendtran-function). |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL_ATTR_CONNECTION_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver associated with the *StatementHandle* does not support the function. |
| IM017 | Polling is disabled in asynchronous notification mode | Whenever the notification model is used, polling is disabled. |
| IM018 | **SQLCompleteAsync** has not been called to complete the previous asynchronous operation on this handle. | If the previous function call on the handle returns SQL_STILL_EXECUTING and if notification mode is enabled, **SQLCompleteAsync** must be called on the handle to do post-processing and complete the operation. |

**SQLNumResultCols** can return any SQLSTATE that can be returned by **SQLPrepare** or **SQLExecute** when called after **SQLPrepare** and before **SQLExecute**, depending on when the data source evaluates the SQL statement associated with the statement.

### Comments
**SQLNumResultCols** can be called successfully only when the statement is in the prepared, executed, or positioned state.

If the statement associated with *StatementHandle* does not return columns, **SQLNumResultCols** sets *\*ColumnCountPtr* to 0.

The number of columns returned by **SQLNumResultCols** is the same value as the SQL_DESC_COUNT field of the IRD.

For more information, see [Was a Result Set Created?](../develop-app/was-a-result-set-created) and [How is Metadata Used?](../develop-app/how-is-metadata-used).

The page is silent on a null `ColumnCountPtr` and lists no `HY009`. The direct-FFI
host policy for a null output pointer is `SQL_ERROR`/`HY009` (the general ODBC
null-output rule); the Driver-Manager capture's `SQL_SUCCESS` is a documented
deviation (see "Host behavior implied" and "Conflicts / pending").

## Semantics from the reference

- The count is the number of columns in the result set and is the same value as
  the `SQL_DESC_COUNT` field of the IRD.
- **If the statement returns no columns, the function sets `*ColumnCountPtr`
  to 0** and succeeds. This is the non-query path.
- The function "can be called successfully only when the statement is in the
  prepared, executed, or positioned state". Called before the statement is
  prepared/executed, or after the cursor/result is closed, it is
  `SQL_ERROR`/`HY010` (function sequence error).
- The reference SQLSTATE table lists `01000`, `08S01`, `HY000`, `HY001`,
  `HY008`, `HY010`, `HY013`, `HY117`, `HYT01`, `IM001`, `IM017`, and `IM018`.
  Only `HY010` is reachable in this host slice; async, cancellation, timeout,
  suspended-transaction, memory, and unsupported-function paths do not exist
  here and no capture produced them.
- The reference does not define behavior for a null `ColumnCountPtr` and lists
  no `HY009`. The direct-FFI host policy is `SQL_ERROR`/`HY009` (the general
  ODBC null-output rule): the state check runs first (a never-executed
  statement with a null pointer is `HY010`), then the null argument check. The
  Driver Manager and the SQL Server drivers return `SQL_SUCCESS` with no write;
  that capture is a documented deviation, kept reference-only as
  `num_result_cols_null_output` (flex/dm) and never replayed. The host policy is
  pinned by `num_result_cols_null_output_direct` (flex/portable, origin `host`).
- After a directly executed statement's cursor is closed, the statement is back
  in its initial state, so a later `SQLNumResultCols` is `HY010`. The capture
  confirms this for both `SQLCloseCursor` and `SQLFreeStmt(SQL_CLOSE)`.

## Scenarios

All scenarios are Phase 1 and are matched only on their `role: "assert"` steps.
Setup steps (`alloc_env`, `set_env_attr`, `alloc_dbc`, `connect`, `alloc_stmt`)
are skipped by the matcher; the SQL Server `connect` warning records are not
asserted. Appended after `describe_col_time`.

Existing (Phase 0a), reused by this spec:

- `num_result_cols_after_execute` (flex / portable) — execute a two-column
  select, then ask for the count; proves the executed path returns 2.
- `num_result_cols_country_revenue` (flex / portable) — execute the two-column
  aggregate, then ask for the count; proves the count is independent of the SQL
  shape and is 2.

Added by the original Phase 1 fixture commit:

- `num_result_cols_before_execute` (flex / portable) — allocate a statement but
  never prepare or execute it; proves `SQL_ERROR`/`HY010`.
- `num_result_cols_after_non_query` (flex / portable) — execute
  `update customers set name = name where customer_id <= 2` (no result set),
  then ask for the count; proves the reference's "returns no columns" rule:
  `SQL_SUCCESS` with count 0.
- `num_result_cols_after_failed_execute` (flex / portable) — execute a
  nonexistent table (whose text also contains the mock sidecar's `FAIL`
  marker), then ask for the count; proves a failed execute leaves the statement
  unexecuted, so the metadata call is `SQL_ERROR`/`HY010`.
- `num_result_cols_after_close_cursor` (flex / portable) — execute a
  one-column select, assert the count 1, close the cursor, then ask again;
  proves the close discards the result metadata and the second call is
  `SQL_ERROR`/`HY010`.
- `num_result_cols_after_free_stmt_close` (flex / portable) — the same sequence
  with `SQLFreeStmt(SQL_CLOSE)`; proves the option behaves like
  `SQLCloseCursor` for metadata.
- `num_result_cols_after_disconnect` (flex / portable) — allocate the
  statement on a connected connection, disconnect, then ask for the count; D1
  invalidation makes the call `SQL_INVALID_HANDLE`.
- `num_result_cols_null_output` (flex / dm) — execute a select, then call with
  a null `ColumnCountPtr`; the Driver Manager/SQL Server driver return
  `SQL_SUCCESS` without writing. The reference is silent on a null
  `ColumnCountPtr` and lists no `HY009`; the capture is kept untouched as a
  documented deviation and is reference-only, never replayed.
- `num_result_cols_invalid_handle` (flex / dm) — `SQLNumResultCols(NULL, ...)`;
  the Driver Manager returns `SQL_INVALID_HANDLE` before the driver. Reference-
  only and never replayed.

Added by this follow-up fixture commit (task
`sql-num-result-cols-null-output-policy`):

- `num_result_cols_null_output_direct` (flex / portable) — appended to the
  Metadata domain list: execute a select, then record the host's direct-FFI
  policy, `SQL_ERROR`/`HY009` (the general ODBC null-output rule), as an
  `origin: "host"` assertion step. No ODBC call produces `HY009` (both the DM
  and the SQL Server driver DLLs return `SQL_SUCCESS`); see the
  expected-outcomes note below. Never replayed until the coder implements the
  policy and the replay runner maps the null-output call.

The prepared state is covered by three Phase 0 `SQLPrepare` fixture scenarios,
all golden: `num_result_cols_after_prepare` (flex/portable:
`SQLPrepare("select customer_id, name from customers order by customer_id")`
then `SQLNumResultCols` -> `SQL_SUCCESS`, columnCount 2),
`num_result_cols_after_prepare_non_query` (flex/portable: `SQLPrepare("")` then
`SQLNumResultCols` -> `SQL_SUCCESS`, columnCount 0), and
`num_result_cols_after_execute_close` (flex/portable: prepare the two-column
select, `SQLExecute`, `SQLCloseCursor`, then `SQLNumResultCols` ->
`SQL_SUCCESS`, columnCount 2, because closing an executed prepared statement's
cursor restores the prepared IRD).

A stale-after-free handle was not added as a separate scenario: it is the same
Driver-Manager screen as the null handle and would duplicate a pure-`dm` path;
the host's `SQL_INVALID_HANDLE` for a stale token is already pinned by the
generic invalid-handle coverage and the registry's `from_handle` check.

## Expected outcomes

From `test-data/expected/function-baselines.json`. `—` means no SQLSTATE and no
`result`; `0`/`1`/`2` under ColumnCount is the captured `result.columnCount`.

| Scenario | Step id | Call | Return | SQLSTATE | ColumnCount | Match |
|---|---|---|---|---|---|---|
| `num_result_cols_after_execute` | `exec_direct` | `SQLExecDirect(stmt, "select customer_id, name from customers order by customer_id")` | `SQL_SUCCESS` | — | — | return |
| `num_result_cols_after_execute` | `num_result_cols` | `SQLNumResultCols(stmt)` | `SQL_SUCCESS` | — | 2 | return, result |
| `num_result_cols_country_revenue` | `exec_direct` | `SQLExecDirect(stmt, <country revenue aggregate>)` | `SQL_SUCCESS` | — | — | return |
| `num_result_cols_country_revenue` | `num_result_cols` | `SQLNumResultCols(stmt)` | `SQL_SUCCESS` | — | 2 | return, result |
| `num_result_cols_before_execute` | `num_result_cols` | `SQLNumResultCols(stmt)` on a never-executed statement | `SQL_ERROR` | `HY010` | — | return, sql_state |
| `num_result_cols_after_prepare` | `prepare` | `SQLPrepare(stmt, "select customer_id, name from customers order by customer_id")` | `SQL_SUCCESS` | — | — | return |
| `num_result_cols_after_prepare` | `num_result_cols` | `SQLNumResultCols(stmt)` | `SQL_SUCCESS` | — | 2 | return, result |
| `num_result_cols_after_prepare_non_query` | `prepare` | `SQLPrepare(stmt, "")` | `SQL_SUCCESS` | — | — | return |
| `num_result_cols_after_prepare_non_query` | `num_result_cols` | `SQLNumResultCols(stmt)` | `SQL_SUCCESS` | — | 0 | return, result |
| `num_result_cols_after_execute_close` | `prepare` | `SQLPrepare(stmt, "select customer_id, name from customers order by customer_id")` | `SQL_SUCCESS` | — | — | return |
| `num_result_cols_after_execute_close` | `execute` | `SQLExecute(stmt)` | `SQL_SUCCESS` | — | — | return, sql_state |
| `num_result_cols_after_execute_close` | `close_cursor` | `SQLCloseCursor(stmt)` | `SQL_SUCCESS` | — | — | return, sql_state |
| `num_result_cols_after_execute_close` | `num_result_cols` | `SQLNumResultCols(stmt)` after close | `SQL_SUCCESS` | — | 2 | return, result |
| `num_result_cols_after_non_query` | `exec_direct` | `SQLExecDirect(stmt, "update customers set name = name where customer_id <= 2")` | `SQL_SUCCESS` | — | — | return |
| `num_result_cols_after_non_query` | `num_result_cols` | `SQLNumResultCols(stmt)` | `SQL_SUCCESS` | — | 0 | return, result |
| `num_result_cols_after_failed_execute` | `exec_direct` | `SQLExecDirect(stmt, "select * from missing_table /* FAIL */")` | `SQL_ERROR` | `42S02` (recorded, not matched) | — | return |
| `num_result_cols_after_failed_execute` | `num_result_cols` | `SQLNumResultCols(stmt)` | `SQL_ERROR` | `HY010` | — | return, sql_state |
| `num_result_cols_after_close_cursor` | `exec_direct` | `SQLExecDirect(stmt, "select customer_id from customers order by customer_id")` | `SQL_SUCCESS` | — | — | return |
| `num_result_cols_after_close_cursor` | `num_result_cols` | `SQLNumResultCols(stmt)` before close | `SQL_SUCCESS` | — | 1 | return, result |
| `num_result_cols_after_close_cursor` | `close_cursor` | `SQLCloseCursor(stmt)` | `SQL_SUCCESS` | — | — | return |
| `num_result_cols_after_close_cursor` | `num_result_cols_2` | `SQLNumResultCols(stmt)` after close | `SQL_ERROR` | `HY010` | — | return, sql_state |
| `num_result_cols_after_free_stmt_close` | `exec_direct` | `SQLExecDirect(stmt, "select customer_id from customers order by customer_id")` | `SQL_SUCCESS` | — | — | return |
| `num_result_cols_after_free_stmt_close` | `num_result_cols` | `SQLNumResultCols(stmt)` before close | `SQL_SUCCESS` | — | 1 | return, result |
| `num_result_cols_after_free_stmt_close` | `free_stmt_SQL_CLOSE` | `SQLFreeStmt(stmt, SQL_CLOSE)` | `SQL_SUCCESS` | — | — | return |
| `num_result_cols_after_free_stmt_close` | `num_result_cols_2` | `SQLNumResultCols(stmt)` after close | `SQL_ERROR` | `HY010` | — | return, sql_state |
| `num_result_cols_after_disconnect` | `disconnect` | `SQLDisconnect(dbc)` | `SQL_SUCCESS` | — (null) | — | return, sql_state |
| `num_result_cols_after_disconnect` | `num_result_cols` | `SQLNumResultCols(stmt)` after the disconnect | `SQL_INVALID_HANDLE` | — (null) | — | return, sql_state |
| `num_result_cols_null_output` | `exec_direct` | `SQLExecDirect(stmt, "select customer_id from customers order by customer_id")` | `SQL_SUCCESS` | — | — | return |
| `num_result_cols_null_output` | `num_result_cols_null_output` | `SQLNumResultCols(stmt, NULL)` | `SQL_SUCCESS` | — | — | return |
| `num_result_cols_invalid_handle` | `num_result_cols` | `SQLNumResultCols(NULL, ...)` | `SQL_INVALID_HANDLE` | — | — | return |
| `num_result_cols_null_output_direct` | `exec_direct` | `SQLExecDirect(stmt, "select customer_id from customers order by customer_id")` | `SQL_SUCCESS` | — | — | return |
| `num_result_cols_null_output_direct` | `num_result_cols_null_output` | `SQLNumResultCols(stmt, NULL)` (host policy, `origin: "host"`, no ODBC call) | `SQL_ERROR` | `HY009` | — | return, sql_state |

Captured (unmatched) detail:

- The `HY010` steps record the message
  `[Microsoft][ODBC Driver Manager] Function sequence error` with native error
  0. The message is advisory; the matched field is the SQLSTATE.
- All successful count steps match `result`; the two original happy paths now
  match `return` and `result` too, pinning count 2. This fixture correction
  changed only their `match` arrays (`["return"]` ->
  `["return", "result"]`); every other pre-existing scenario object is
  byte-identical, and the new scenarios match `result` where the count is the
  behavior under test.
- The failed-execute step records `42S02` and SQL Server's message; neither is
  matched, because both are server-specific. The SQL text carries the mock
  sidecar's `FAIL` marker so replay reproduces the failed execute.
- `SQL_INVALID_HANDLE` steps record no diagnostics and no SQLSTATE.
  `num_result_cols_after_disconnect` matches `sql_state` and the capture records
  none, so the host must also leave no diagnostic state for the invalid handle.
- `num_result_cols_null_output_direct`'s `num_result_cols_null_output` step is a
  host-policy expectation, not a capture: it carries `origin: "host"`, no
  result, and no diagnostics, and is produced by the baseline tool's
  `RecordHostPolicy` path without calling ODBC. The DM and both SQL Server
  drivers return `SQL_SUCCESS` for a null `ColumnCountPtr` (verified directly
  against `msodbcsql18.dll` and `SQLSRV32.DLL`), so no ODBC capture can record
  `HY009`. The existing `num_result_cols_null_output` capture stays unchanged
  as the documented deviation.

## Host behavior implied

`SQLNumResultCols` reads host-local statement state; it sends no request to the
sidecar and holds no object lock across I/O.

- **Executed result set:** the statement's IRD is materialized from
  `Result.columns` when `SQLExecDirect` installs a result set
  (`Statement.ird.materialize`, ADR 0003 section 3). The count is the IRD record
  count (`stmt.ird.records().len()`), which is the captured 2 for the two-column
  selects and 1 for `select customer_id ...`.
- **Executed non-query:** a successful execute with no result set returns 0.
  The current `Statement.result: Mutex<Option<ResultSet>>` is `None` both before
  any execute and after a successful non-query execute, so the coder must add
  the minimal state that distinguishes "executed successfully, no result set"
  (0) from "never executed" (`HY010`). A single "last execute succeeded" flag,
  or installing an empty result set with a zero-column `Result`, satisfies the
  contract; the choice is the coder's, but the observable behavior is fixed.
- **Never executed / failed execute:** `SQLExecDirect` clears the previous
  result and IRD before the round trip, so a failed execute leaves the
  statement unexecuted; the count call is `SQL_ERROR`/`HY010`.
- **Closed cursor:** `SQLCloseCursor` and `SQLFreeStmt(SQL_CLOSE)` discard the
  result set (`Statement.result` becomes `None`). The metadata call after a
  close is `SQL_ERROR`/`HY010`, so the "executed" state (or the installed
  empty result) must also be cleared by close. Note that the current close
  paths take/replace `Statement.result` but do **not** clear the IRD records
  (`Statement.ird`): reading the stale IRD count after a close would return the
  pre-close count and fail this capture, so the implementation must gate on the
  result/executed state (or clear the IRD on close). This is the key state
  boundary for the coder: unlike `SQLGetData` after close (`24000`), the
  never-executed and closed states are the same `HY010` for
  `SQLNumResultCols`.
  With no open cursor — a successful non-query — both close paths leave the
  executed state intact: `SQLFreeStmt(SQL_CLOSE)` succeeds with no effect and
  `SQLCloseCursor` returns `24000`, and `SQLNumResultCols` still reports 0. The
  reference says `SQL_CLOSE` "has no effect on the application if no cursor is
  open."
- **Disconnected connection:** the D1 invalidation check must run before
  reading the IRD and return `SQL_INVALID_HANDLE`.
- **Null `ColumnCountPtr`:** the reference is silent and lists no `HY009`; the
  host defines direct-FFI policy as `SQL_ERROR`/`HY009` (the general ODBC
  null-output rule) on an executed statement, without dereferencing the null
  pointer. The state check precedes the argument check: a never-executed
  statement with a null pointer is `HY010`. The DM and SQL Server driver
  captures return `SQL_SUCCESS` with no write; that is a documented deviation
  (`num_result_cols_null_output`, `flex`/`dm`, reference-only), pinned by
  `num_result_cols_null_output_direct` for direct-FFI hosts and by the
  host-local test in `test-harness/tests/statement_num_result_cols.rs`.

## Replay plan

- `DriverApi` and replay arm: `DriverApi::num_result_cols(stmt: SQLHSTMT) ->
  (SQLRETURN, SQLSMALLINT)` and the `SQLNumResultCols` arm in
  `test-harness/src/function_baseline_replay.rs::execute_step` already exist
  and replay the eleven pre-existing golden scenarios. The arm reads the `handle` argument
  through `ReplayState::handle` (`"stmt"`) and produces
  `result = {"columnCount": n}` only when the return is `SQL_SUCCESS` or
  `SQL_SUCCESS_WITH_INFO`, mirroring the `SQLGetData` arm's success-gated
  `result`. The new work for the host-policy step is a
  `DriverApi::num_result_cols_null_output(stmt: SQLHSTMT) -> SQLRETURN` method
  (which passes a null `ColumnCountPtr` to `SQLNumResultCols`) plus an
  `output: "null"` branch in the `SQLNumResultCols` arm that calls it instead
  of the non-null `num_result_cols` method. The `dm` scenario
  `num_result_cols_null_output` still needs no null-output path because policy
  excludes it.
- Replay test location and scenario filter: the golden replay in
  `test-harness/tests/function_baseline_replay.rs`
  (`function_baselines_replay_against_the_mock`) drives
  `function_baseline_replay::replay_document` against the mock sidecar; the
  harness CLI runs the same set with `--replay`.
- `PENDING_REPLAY` entries this spec adds: **one** — the follow-up scenario
  `num_result_cols_null_output_direct`, with the reason "awaited
  implementation: the host returns SQL_SUCCESS until the HY009 policy lands;
  the replay runner needs a null-output SQLNumResultCols call". It is flex /
  portable, so it must be replayed; until the coder implements the HY009
  policy and the replay runner gains the null-output method/branch it stays in
  `PENDING_REPLAY` and is expected to fail replay. The eleven pre-existing
  flex/portable `num_result_cols_*` scenarios are already in the golden pin
  (`replayable_scenarios_are_the_expected_set`) and replay green against the
  mock; `SQLNumResultCols` is in `SUPPORTED_CALLS`. The coder moves
  `num_result_cols_null_output_direct` out of `PENDING_REPLAY` and into the
  golden pin once the policy and replay call land; the golden set is unchanged
  in this fixture commit.
- Mock dependencies (implementation-commit harness work, not fixture work):
  the mock already covers the eleven golden scenarios. It handles
  `update customers set name = name where customer_id <= 2` as an affected row
  count (`DmlReply::Affected(2)`), returns both columns for
  `select customer_id, name from customers order by customer_id`, handles the
  `country_revenue` aggregate, the `FAIL` marker, and the one-column select,
  and the golden replay passes. The only new replay work is the null-output
  `SQLNumResultCols` call for `num_result_cols_null_output_direct`, which
  crosses no wire request.
- Assertions: `step_matches` over the steps above; setup steps are skipped.
- Fixture-commit totals: the catalog now holds 1036 scenarios; the golden pin
  in `replayable_scenarios_are_the_expected_set` is unchanged by this follow-up
  fixture commit. `num_result_cols_null_output_direct` is the single new
  explicit `PENDING_REPLAY` entry; it fails replay (awaited implementation)
  until the coder lands the HY009 policy and the null-output replay call.
- The closing record for the null-output policy is
  `DEF-2026-12-02-sqlnumresultcols-with-a-null-columncount` (resolved by this
  task; see `docs/archive/deferred/archive/2026-12.md`); its host-local test is
  `test-harness/tests/statement_num_result_cols.rs`
  (`statement_num_result_cols`, null-output assertions: executed -> `HY009`,
  never-executed -> `HY010`). The test is red until the coder implements the
  policy.
- When the coder implements the HY009 policy and adds the null-output replay
  call, `num_result_cols_null_output_direct` should replay green and move to
  the golden pin. If it deviates, do not delete a matched field: add it to
  `PENDING_REPLAY` with the deviation reason and record it in
  `docs/archive/deferred.md`.

Per-scenario outcome:

| Scenario | Classification | Outcome |
|---|---|---|
| `num_result_cols_after_execute` | flex / portable | golden (replayed green): the executed select reports count 2. |
| `num_result_cols_country_revenue` | flex / portable | golden (replayed green): the aggregate reports count 2. |
| `num_result_cols_before_execute` | flex / portable | golden (replayed green): a never-executed statement is `HY010`. |
| `num_result_cols_after_prepare` | flex / portable | golden (replayed green): a prepared select reports count 2. |
| `num_result_cols_after_prepare_non_query` | flex / portable | golden (replayed green): a prepared non-query reports count 0. |
| `num_result_cols_after_execute_close` | flex / portable | golden (replayed green): closing an executed prepared statement's cursor restores the prepared IRD, so the count is 2. |
| `num_result_cols_after_non_query` | flex / portable | golden (replayed green): the host reports 0 for the non-query (`update customers set name = name where customer_id <= 2`). |
| `num_result_cols_after_failed_execute` | flex / portable | golden (replayed green): a failed execute leaves the statement unexecuted (`HY010`). |
| `num_result_cols_after_close_cursor` | flex / portable | golden (replayed green): pre-close count 1, post-close `HY010`. |
| `num_result_cols_after_free_stmt_close` | flex / portable | golden (replayed green): pre-close count 1, post-close `HY010`. |
| `num_result_cols_after_disconnect` | flex / portable | golden (replayed green): D1 invalidation makes the call `SQL_INVALID_HANDLE`. |
| `num_result_cols_null_output` | flex / dm | never replayed: the reference is silent on a null output pointer; the DM capture records the documented `SQL_SUCCESS` deviation; reference-only. |
| `num_result_cols_invalid_handle` | flex / dm | never replayed: the Driver Manager screens the null handle; reference-only. |
| `num_result_cols_null_output_direct` | flex / portable | explicit `PENDING_REPLAY` ("awaited implementation: the host returns SQL_SUCCESS until the HY009 policy lands; the replay runner needs a null-output SQLNumResultCols call"); expected `SQL_ERROR`/`HY009`; green and moved to the golden pin once the coder implements the policy and the replay runner adds `DriverApi::num_result_cols_null_output` plus the `output: "null"` branch. |

## Conflicts / pending

- **No reference-vs-capture conflict.** The captured `HY010` paths match the
  reference's "prepared, executed, or positioned only" rule; the non-query path
  matches "sets `*ColumnCountPtr` to 0"; the null and disconnected handles
  return `SQL_INVALID_HANDLE`.
- **Sequence errors are Driver-Manager-message-screened but portable.** The
  `HY010` captures carry
  `[Microsoft][ODBC Driver Manager] Function sequence error`, and the
  before-execute/after-close calls are screened before the SQL Server driver
  sees them. They are still classified flex/portable, following the existing
  `execute_before_prepare` and `fetch_before_exec_direct` precedent: direct-FFI
  callers (the ABI tests and the harness) bypass the Driver Manager, so the host
  must implement the sequence rule itself, and the capture's `origin` heuristic
  already mislabels DM diagnostics as `driver`. The scenarios replay against the
  mock and pin the host's own state checks.
- **Null output pointer: host policy `HY009`, DM capture deviation.** The
  reference is silent on a null `ColumnCountPtr` and lists no `HY009`. The DM
  and both SQL Server drivers return `SQL_SUCCESS` with no write, so the
  existing `num_result_cols_null_output` scenario stays `flex`/`dm` and
  reference-only. The host's direct-FFI policy is `SQL_ERROR`/`HY009` (the
  general ODBC null-output rule); `num_result_cols_null_output_direct` pins it
  with an `origin: "host"` assertion step, and the host-local test in
  `test-harness/tests/statement_num_result_cols.rs` covers it. The state check
  precedes the argument check (never-executed statement with a null pointer is
  `HY010`). This resolves
  `DEF-2026-12-02-sqlnumresultcols-with-a-null-columncount`.
- **Prepared state is covered by golden scenarios.** The reference allows
  `SQLNumResultCols` in the prepared state; `num_result_cols_after_prepare`
  (prepared select, count 2) and `num_result_cols_after_prepare_non_query`
  (prepared non-query, count 0), from the Phase 0 `SQLPrepare` fixture, are
  flex/portable golden and replay green.
- **Modify the mock only for the null-output call.** The mock already handles
  the non-query (`update customers set name = name where customer_id <= 2` as
  `DmlReply::Affected(2)`, count 0), the two-column select, the aggregate, the
  `FAIL` marker, and the one-column select, so the eleven golden scenarios
  replay green. The only new replay work is the null-output `SQLNumResultCols`
  call for `num_result_cols_null_output_direct`.
- **No timeout/cancel test.** `SQLNumResultCols` reads host-local metadata and
  sends nothing to the sidecar, so there is no request deadline or cancellation
  path to test; issue #1 and ADR 0002 do not apply to this function.
