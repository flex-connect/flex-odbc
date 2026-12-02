# SQLNumResultCols (Phase 1)

This spec covers `SQLNumResultCols`, the first Phase 1 metadata function
(ADR 0003 section 6, Sequencing step 2). It reads the statement's implementation
row descriptor (IRD) and reports its record count; it does not cross the
transport. The behavior is captured from `odbc32.dll` (the Windows Driver
Manager) against the SQL Server driver (`SQLSRV32.DLL` 10.00.26100, DBMS
16.00.4245); the fixture adds eight scenarios to the end of the `Metadata`
domain list and widens the two original happy paths to assert the captured
column count. No flex-odbc implementation exists yet; every outcome below is the
captured SQL Server / Driver Manager behavior.

## Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlnumresultcols-function?view=sql-server-ver17
- Related: [SQLDescribeCol](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqldescribecol-function?view=sql-server-ver17),
  [SQLColAttribute](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlcolattribute-function?view=sql-server-ver17),
  [SQLCloseCursor](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlclosecursor-function?view=sql-server-ver17),
  [SQLFreeStmt](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlfreestmt-function?view=sql-server-ver17)

Signature:

```c
SQLRETURN SQLNumResultCols(
     SQLHSTMT      StatementHandle,
     SQLSMALLINT * ColumnCountPtr);
```

`StatementHandle` is the statement; `ColumnCountPtr` is an output buffer for
the number of columns in the result set (a bound bookmark column is not
counted). The reference returns `SQL_SUCCESS`, `SQL_SUCCESS_WITH_INFO`,
`SQL_STILL_EXECUTING`, `SQL_ERROR`, or `SQL_INVALID_HANDLE`.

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
- The reference does not define behavior for a null `ColumnCountPtr`; that is
  an application error, captured as Driver-Manager/undefined behavior and kept
  reference-only (see below).
- After a directly executed statement's cursor is closed, the statement is back
  in its initial state, so a later `SQLNumResultCols` is `HY010`. The capture
  confirms this for both `SQLCloseCursor` and `SQLFreeStmt(SQL_CLOSE)`.

## Scenarios

All scenarios are Phase 1 and are matched only on their `role: "assert"` steps.
Setup steps (`alloc_env`, `set_env_attr`, `alloc_dbc`, `connect`, `alloc_stmt`)
are skipped by the matcher; the SQL Server `connect` warning records are not
asserted. Appended after `describe_col_double`.

Existing (Phase 0a), reused by this spec:

- `num_result_cols_after_execute` (flex / portable) — execute a two-column
  select, then ask for the count; proves the executed path returns 2.
- `num_result_cols_country_revenue` (flex / portable) — execute the two-column
  aggregate, then ask for the count; proves the count is independent of the SQL
  shape and is 2.

Added by this fixture commit:

- `num_result_cols_before_execute` (flex / portable) — allocate a statement but
  never prepare or execute it; proves `SQL_ERROR`/`HY010`.
- `num_result_cols_after_non_query` (flex / portable) — execute
  `set nocount on` (no result set), then ask for the count; proves the
  reference's "returns no columns" rule: `SQL_SUCCESS` with count 0.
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
  `SQL_SUCCESS` without writing. The reference does not define this; reference-
  only and never replayed.
- `num_result_cols_invalid_handle` (flex / dm) — `SQLNumResultCols(NULL, ...)`;
  the Driver Manager returns `SQL_INVALID_HANDLE` before the driver. Reference-
  only and never replayed.

A prepared-but-not-executed case (`SQLPrepare` then `SQLNumResultCols`) is
reference-defined but not captured: flex does not implement `SQLPrepare` yet,
so the scenario would add a second pending dependency. It belongs to the
`SQLPrepare`/`SQLExecute` PR and is recorded in "Conflicts / pending".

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
| `num_result_cols_after_non_query` | `exec_direct` | `SQLExecDirect(stmt, "set nocount on")` | `SQL_SUCCESS` | — | — | return |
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
- **Null `ColumnCountPtr`:** the reference does not define it. The capture
  shows `SQL_SUCCESS` with no write. The host should not dereference a null
  output pointer (guard the write), but it is not required to match the
  captured success because the scenario is `dm` and never replayed.

## Replay plan

- `DriverApi` methods needed: a `num_result_cols(stmt: SQLHSTMT) ->
  (SQLRETURN, SQLSMALLINT)` method on the `DriverApi` trait (named after the
  entrypoint without the `SQL` prefix), plus a `SQLNumResultCols` arm in
  `test-harness/src/function_baseline_replay.rs::execute_step`. The arm reads
  the `handle` argument through `ReplayState::handle` (`"stmt"`) and produces
  `result = {"columnCount": n}` only when the return is `SQL_SUCCESS` or
  `SQL_SUCCESS_WITH_INFO`, mirroring the `SQLGetData` arm's success-gated
  `result`. The `dm` scenarios need no null-output path because policy excludes
  them.
- Replay test location and scenario filter: the golden replay in
  `test-harness/tests/function_baseline_replay.rs`
  (`function_baselines_replay_against_the_mock`) drives
  `function_baseline_replay::replay_document` against the mock sidecar; the
  harness CLI runs the same set with `--replay`.
- `PENDING_REPLAY` entries this spec adds: **none**. Every flex/portable
  scenario is auto-pending because `SQLNumResultCols` is in `KNOWN_CALLS` but
  not in `SUPPORTED_CALLS`; `classify_scenario` reports the "no replay mapping"
  reason. No explicit entry is needed until a mapping exists and behaves
  differently from the capture.
- Mock dependencies (implementation-commit harness work, not fixture work):
  - `set nocount on` must return an empty `Result` and an empty page so the
    non-query count is 0; today `demo_result` returns one column for it.
  - `select customer_id, name from customers order by customer_id` (the
    `num_result_cols_after_execute` SQL) must return the two captured columns
    (`customer_id`, `name`); today it is unrecognized and `demo_result` falls
    through to one column, so the asserted count 2 would fail.
  - The `country_revenue` aggregate is already a `GOLDEN_CASES` entry with two
    columns, the failed execute already fails on the `FAIL` marker, and
    `select customer_id from customers order by customer_id` already returns
    one column, so the remaining scenarios need no mock change.
- Assertions: `step_matches` over the steps above; setup steps are skipped.
- Fixture-commit totals against the mock over the 105 catalog scenarios:
  **54 passed, 4 explicit pending, 27 auto-pending, 20 excluded by policy**
  (capture-only or `dm`). The golden pin in
  `replayable_scenarios_are_the_expected_set` is unchanged.
- When the coder adds the mapping and the entrypoint matches the capture, the
  eight flex/portable `num_result_cols_*` scenarios should replay green and join
  the golden pin (54 -> 62). If any one deviates, do not delete a matched
  field: add it to `PENDING_REPLAY` with the deviation reason and record it in
  `docs/deferred.md`.

Per-scenario outcome:

| Scenario | Classification | Outcome |
|---|---|---|
| `num_result_cols_after_execute` | flex / portable | auto-pending on `SQLNumResultCols`; green once mapped if the executed select reports count 2 (the mock must return both columns). |
| `num_result_cols_country_revenue` | flex / portable | auto-pending on `SQLNumResultCols`; green once mapped if the aggregate reports count 2 (already a two-column golden case). |
| `num_result_cols_before_execute` | flex / portable | auto-pending on `SQLNumResultCols`; green once mapped if a never-executed statement is `HY010`. |
| `num_result_cols_after_non_query` | flex / portable | auto-pending; green once mapped if the host reports 0 and the mock returns a zero-column result for the non-query. |
| `num_result_cols_after_failed_execute` | flex / portable | auto-pending; green once mapped if a failed execute leaves the statement unexecuted (`HY010`). |
| `num_result_cols_after_close_cursor` | flex / portable | auto-pending; green once mapped if the pre-close count is 1 and the post-close call is `HY010`. |
| `num_result_cols_after_free_stmt_close` | flex / portable | auto-pending; green once mapped if the pre-close count is 1 and the post-close call is `HY010`. |
| `num_result_cols_after_disconnect` | flex / portable | auto-pending; green once mapped if D1 invalidation makes the call `SQL_INVALID_HANDLE`. |
| `num_result_cols_null_output` | flex / dm | never replayed: the reference does not define a null output pointer; reference-only. |
| `num_result_cols_invalid_handle` | flex / dm | never replayed: the Driver Manager screens the null handle; reference-only. |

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
- **Null output pointer is undefined and reference-only.** The reference does
  not give a SQLSTATE or return code for a null `ColumnCountPtr`; the capture
  shows `SQL_SUCCESS` with no write. It is `portability: "dm"`, never replayed,
  and does not pin host behavior.
- **Prepared-but-not-executed is deferred to `SQLPrepare`.** The reference
  allows `SQLNumResultCols` in the prepared state, but flex has no
  `SQLPrepare`/`SQLExecute` yet. Capturing it now would add a second pending
  entrypoint; the scenario belongs to the query-lifecycle PR (ADR 0003
  Sequencing step 3).
- **Non-query replay needs a mock capability.** The mock returns a demo result
  for unrecognized SQL, so `num_result_cols_after_non_query` requires the
  implementation commit to model the captured non-query (zero-column result).
  This is harness work outside a baseline-only fixture commit; until then the
  scenario stays auto-pending on `SQLNumResultCols`, like the rest.
- **No timeout/cancel test.** `SQLNumResultCols` reads host-local metadata and
  sends nothing to the sidecar, so there is no request deadline or cancellation
  path to test; issue #1 and ADR 0002 do not apply to this function.
