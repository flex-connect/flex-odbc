# SQLRowCount (Phase 1)

This spec covers `SQLRowCount`, the fourth Phase 1 metadata function (ADR 0003
section 6, Sequencing step 2). It reports the row count cached by the last
execute; for the current SELECT/non-query path that count is `-1`. It is
host-local state and does not cross the transport. The behavior is captured from
`odbc32.dll` (the Windows Driver Manager) against the SQL Server driver
(`SQLSRV32.DLL` 10.00.26100, DBMS 16.00.4245).

The fixture strengthens the pre-existing `row_count_for_select` capture to
assert its recorded `-1` and appends eight state/edge scenarios to the end of
the `Metadata` domain list. No flex-odbc implementation exists yet; every
outcome below is the captured SQL Server / Driver Manager behavior.

`SQLRowCount` takes only a handle and a numeric output pointer, so it has no
wide (`SQL...W`) form and no ANSI/wide entrypoint split.

## Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlrowcount-function?view=sql-server-ver17
- [Determining the Number of Affected Rows](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/determining-the-number-of-affected-rows?view=sql-server-ver17)
- Related: [SQLExecDirect](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlexecdirect-function?view=sql-server-ver17),
  [SQLCloseCursor](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlclosecursor-function?view=sql-server-ver17),
  [SQLFreeStmt](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlfreestmt-function?view=sql-server-ver17),
  [SQLDisconnect](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqldisconnect-function?view=sql-server-ver17)

Signature:

```c
SQLRETURN SQLRowCount(
     SQLHSTMT   StatementHandle,
     SQLLEN *   RowCountPtr);
```

## Semantics from the reference

- `StatementHandle` is the statement. `RowCountPtr` points to an `SQLLEN`
  output. For `UPDATE`, `INSERT`, and `DELETE` statements, for the
  `SQL_ADD`/`SQL_UPDATE_BY_BOOKMARK`/`SQL_DELETE_BY_BOOKMARK` operations of
  `SQLBulkOperations`, and for the `SQL_UPDATE`/`SQL_DELETE` operations of
  `SQLSetPos`, the value is the number of affected rows or `-1` when that number
  is not available.
- `SQLExecute`, `SQLExecDirect`, `SQLBulkOperations`, `SQLSetPos`, and
  `SQLMoreResults` set `SQL_DIAG_ROW_COUNT` and cache the row count.
  `SQLRowCount` returns the cached value. The cache is valid until the
  statement is returned to the prepared or allocated state, the statement is
  re-executed, or `SQLCloseCursor` is called. A later function call may reset
  `SQL_DIAG_ROW_COUNT` to 0 without changing the value `SQLRowCount` returns.
- **For any other statement or function the value is driver-defined.** Many
  data sources cannot know the number of rows a **SELECT** will return before
  fetching, so applications must not rely on a SELECT row count. This is the
  clause that governs the current SELECT path.
- Returns `SQL_SUCCESS`, `SQL_SUCCESS_WITH_INFO`, `SQL_ERROR`, or
  `SQL_INVALID_HANDLE`.
- Diagnostics: `01000`, `HY000`, `HY001`, `HY010`, `HY013`, `HY117`, `HYT01`,
  `IM001`. The `HY010` row is the reachable one: the function was called before
  `SQLExecute`, `SQLExecDirect`, `SQLBulkOperations`, or `SQLSetPos`, or an
  asynchronous operation was still running. Async, canceled, timed-out,
  suspended-transaction, memory, and unsupported-function paths do not exist in
  this host slice, so none of the other states is reachable.
- The reference gives no behavior for a null `RowCountPtr`; it is an
  application error (see "Conflicts / pending").

## Scenarios

All scenarios are Phase 1 and are matched only on their `role: "assert"` steps.
Setup steps (`alloc_env`, `set_env_attr`, `alloc_dbc`, `connect`, `alloc_stmt`)
are skipped by the matcher; the SQL Server `connect` warning records are not
asserted. The eight new scenarios are appended after
`col_attribute_count_ignores_column`, the end of the `Metadata` domain list.

Existing (Phase 0a), strengthened by this fixture:

- `row_count_for_select` (flex / portable) — execute
  `select customer_id, name from customers order by customer_id`, then ask for
  the row count; proves `SQL_SUCCESS` with `-1`. The capture already recorded
  `rowCount` `-1`; the fixture now asserts it (`match` `["return"]` ->
  `["return", "result"]`).

Added by this fixture commit:

- `row_count_before_execute` (flex / portable) — allocate a statement and never
  execute it; proves `SQL_ERROR`/`HY010`.
- `row_count_after_close_cursor` (flex / portable) — execute a one-column
  select, `SQLCloseCursor`, then ask for the row count; proves `SQL_ERROR`/
  `HY010`.
- `row_count_after_free_stmt_close` (flex / portable) — the same sequence with
  `SQLFreeStmt(SQL_CLOSE)`; proves the option behaves like `SQLCloseCursor` for
  the count.
- `row_count_after_failed_execute` (flex / portable) — execute a nonexistent
  table (whose text also contains the mock sidecar's `FAIL` marker), then ask
  for the row count; proves a failed execute leaves the statement unexecuted,
  so the call is `SQL_ERROR`/`HY010`.
- `row_count_after_non_query` (flex / portable) — execute `set nocount on`
  (a successful non-DML statement), then ask for the row count; the captured
  value is `-1`.
- `row_count_empty_result_set` (flex / portable) — execute
  `select customer_id from customers where 1 = 0` (zero rows), then ask for the
  row count; proves the call succeeds and reports 0. The host detects an empty
  initial result page at execute time, so this is host-local and implementable.
- `row_count_after_disconnect` (flex / portable) — execute a one-column select,
  `SQLDisconnect`, then ask for the row count; D1 invalidation makes the call
  `SQL_INVALID_HANDLE`.
- `row_count_null_handle` (flex / dm) — `SQLRowCount(NULL, ...)`; the Driver
  Manager returns `SQL_INVALID_HANDLE`. Reference-only, never replayed.

A prepared-but-not-executed statement is not a separate scenario: the reference
requires an execute before `SQLRowCount`, so the prepared state is the same
`HY010` as the never-executed state. Prepared-then-executed coverage belongs to
the `SQLPrepare`/`SQLExecute` PR (ADR 0003 Sequencing step 4).

A null `RowCountPtr` is not captured because the reference defines no behavior
for it; see "Conflicts / pending". Searched-DML counts (`INSERT`/`UPDATE`/
`DELETE`) are deliberately not captured: they need the `OperationResponse`
status shape (see "DML deferral").

## Expected outcomes

From `test-data/expected/function-baselines.json`. `—` means no SQLSTATE and no
`result`; `-1`/`0` is the captured `result.rowCount`.

| Scenario | Step id | Call | Return | SQLSTATE | RowCount | Match |
|---|---|---|---|---|---|---|
| `row_count_for_select` | `exec_direct` | `SQLExecDirect(stmt, "select customer_id, name ...")` | `SQL_SUCCESS` | — | — | return |
| `row_count_for_select` | `row_count` | `SQLRowCount(stmt)` | `SQL_SUCCESS` | — | -1 | return, result |
| `row_count_before_execute` | `row_count` | `SQLRowCount(stmt)` on a never-executed statement | `SQL_ERROR` | `HY010` | — | return, sql_state |
| `row_count_after_close_cursor` | `exec_direct` | `SQLExecDirect(stmt, "select customer_id ...")` | `SQL_SUCCESS` | — | — | return |
| `row_count_after_close_cursor` | `close_cursor` | `SQLCloseCursor(stmt)` | `SQL_SUCCESS` | — | — | return |
| `row_count_after_close_cursor` | `row_count` | `SQLRowCount(stmt)` after close | `SQL_ERROR` | `HY010` | — | return, sql_state |
| `row_count_after_free_stmt_close` | `exec_direct` | same select | `SQL_SUCCESS` | — | — | return |
| `row_count_after_free_stmt_close` | `free_stmt_SQL_CLOSE` | `SQLFreeStmt(stmt, SQL_CLOSE)` | `SQL_SUCCESS` | — | — | return |
| `row_count_after_free_stmt_close` | `row_count` | `SQLRowCount(stmt)` after close | `SQL_ERROR` | `HY010` | — | return, sql_state |
| `row_count_after_failed_execute` | `exec_direct` | `SQLExecDirect(stmt, "select * from missing_table /* FAIL */")` | `SQL_ERROR` | `42S02` (recorded, not matched) | — | return |
| `row_count_after_failed_execute` | `row_count` | `SQLRowCount(stmt)` after the failure | `SQL_ERROR` | `HY010` | — | return, sql_state |
| `row_count_after_non_query` | `exec_direct` | `SQLExecDirect(stmt, "set nocount on")` | `SQL_SUCCESS` | — | — | return |
| `row_count_after_non_query` | `row_count` | `SQLRowCount(stmt)` | `SQL_SUCCESS` | — | -1 | return, result |
| `row_count_empty_result_set` | `exec_direct` | `SQLExecDirect(stmt, "select customer_id from customers where 1 = 0")` | `SQL_SUCCESS` | — | — | return |
| `row_count_empty_result_set` | `row_count` | `SQLRowCount(stmt)` | `SQL_SUCCESS` | — | 0 | return, result |
| `row_count_after_disconnect` | `exec_direct` | one-column select | `SQL_SUCCESS` | — | — | return |
| `row_count_after_disconnect` | `disconnect` | `SQLDisconnect(dbc)` | `SQL_SUCCESS` | — (null) | — | return, sql_state |
| `row_count_after_disconnect` | `row_count` | `SQLRowCount(stmt)` after disconnect | `SQL_INVALID_HANDLE` | — (null) | — | return, sql_state |
| `row_count_null_handle` | `row_count` | `SQLRowCount(NULL, ...)` | `SQL_INVALID_HANDLE` | — | — | return |

Captured (unmatched) detail:

- The `HY010` steps carry
  `[Microsoft][ODBC Driver Manager] Function sequence error` with native error
  0. The message is advisory; the matched field is the SQLSTATE.
- The failed-execute step records `42S02` and SQL Server's message; neither is
  matched, because both are server-specific. The SQL text carries the mock
  sidecar's `FAIL` marker so replay reproduces the failed execute.
- `SQL_INVALID_HANDLE` steps record no diagnostics and no SQLSTATE.
  `row_count_after_disconnect` matches `sql_state` and the capture records none,
  so the host must also leave no diagnostic state for the invalid handle.
- `row_count_empty_result_set` pins `rowCount` 0: the zero-row SELECT is on the
  empty-initial-result-page path, which the host can detect at execute time.
- Only `row_count_for_select`'s `match` array changed among the pre-existing
  scenario objects (`["return"]` -> `["return", "result"]`); the fixture diff
  is otherwise add-only (eight appended scenarios). Two consecutive full
  captures are byte-identical (148 scenarios).

## Why the row count is `-1` (and `0` for an empty result)

The reference defines the row count only for DML and the bulk/positioned
operations; for every other statement the value is driver-defined. A SELECT's
row count is generally unknown before fetching, so SQL Server returns `-1` for
the captured non-empty SELECT and for the successful non-query (`set nocount
on`). ADR 0003 section 6 pins that interim behavior: the host does not count the
rows a non-empty SELECT will return and always reports "not available" (`-1`)
after a successful execute.

The zero-row SELECT is the boundary the capture surfaced: SQL Server can know
the result is empty and reports `0`. The decision is to follow the capture. The
host already receives the first page with the execute reply, so it can detect an
empty initial result page (a result set with columns but no buffered rows and no
`has_more`) and cache `0`; every other successful execute caches `-1`, including
a non-query (which has no result set at all). That is host-local, needs no
protocol change, and is implementable at execute time. The count is fixed when
the result is installed, so later fetches do not change it. The refined behavior
is:

- zero-row SELECT (empty initial result page): `0`;
- non-empty SELECT: `-1`;
- successful non-query (`set nocount on`): `-1`.

## DML deferral

Searched-DML row counts are out of scope for this PR. The reference gives them
their real meaning (affected rows, or `-1` when unavailable), but replaying one
requires `OperationResponse` to express `SQL_NO_DATA` (a zero-row DML) and
`SQL_SUCCESS_WITH_INFO` (for example an informational SQLSTATE); today the
response carries only `success`, one SQLSTATE, and optional result/page payloads,
and the host maps every `success = false` reply to `SQL_ERROR`. ADR 0003
section 6 defers DML semantics with that response-shape change, and the existing
`docs/deferred.md` entry "SQLRowCount for searched DML needs the response status
shape" tracks it. No `INSERT`/`UPDATE`/`DELETE` scenario is added here; when the
status shape lands, capture the DML counts and extend this spec.

## Host behavior implied

`SQLRowCount` reads host-local statement state; it sends no request to the
sidecar and holds no object lock across I/O.

- **State gate:** the function succeeds only after a successful execute. The
  statement needs the minimal "last execute succeeded" state that
  `SQLNumResultCols` also requires (a flag or an installed result set); the
  current `Statement.result: Mutex<Option<ResultSet>>` is `None` both before any
  execute and after a successful non-query, so the coder must distinguish those.
- **Value:** on success return the count cached when the result was installed
  through `RowCountPtr`: `0` when the execute produced an empty initial result
  page (a zero-row SELECT), otherwise `-1` for the non-empty SELECT and
  non-query paths. The host inspects the first page the execute already
  returned, and later fetches do not change the cached value, so this needs no
  extra IPC. Searched-DML counts wait for the response shape above.
- **Never executed / failed execute:** `SQLExecDirect` clears the previous
  result before the round trip, so a failed execute leaves the statement
  unexecuted; the call is `SQL_ERROR`/`HY010`.
- **Closed cursor:** `SQLCloseCursor` and `SQLFreeStmt(SQL_CLOSE)` discard the
  result set and reset the statement to its initial state, so the call after a
  close is `SQL_ERROR`/`HY010`. (For a successful non-query, `SQL_CLOSE` has no
  effect because no cursor is open; that path is not separately captured and
  the count would still be `-1`.)
- **Disconnected connection:** the D1 invalidation check runs before the state
  gate and returns `SQL_INVALID_HANDLE`.
- **Null `RowCountPtr`:** the reference defines no behavior; the host guards the
  pointer rather than dereferencing it. No scenario pins it.
- **Error precedence:**
  1. A stale token or a disconnected connection is `SQL_INVALID_HANDLE` (D1),
     checked first.
  2. A statement with no successful execute (never executed, failed execute, or
     a closed cursor) is `SQL_ERROR`/`HY010`.
  3. Otherwise `SQL_SUCCESS` with the cached count (`0` for an empty initial
     result page, otherwise `-1`).
  The reference's other SQLSTATEs (`HY001`, `HY013`, `HY117`, `HYT01`,
  `IM001`) have no reachable path in this host slice.

## Replay plan

- `DriverApi` methods needed: a `row_count(stmt: SQLHSTMT) -> (SQLRETURN,
  SQLLEN)` method on the `DriverApi` trait (named after the entrypoint without
  the `SQL` prefix), plus a `SQLRowCount` arm in
  `test-harness/src/function_baseline_replay.rs::execute_step` and
  `SQLRowCount` added to `SUPPORTED_CALLS`. The arm reads the `handle` argument
  through `ReplayState::handle` (`"stmt"`) and produces
  `result = {"rowCount": n}` only when the return is `SQL_SUCCESS` or
  `SQL_SUCCESS_WITH_INFO`, mirroring the `SQLNumResultCols` arm; error steps
  produce no result. The `dm` scenario needs no null-output path because policy
  excludes it.
- Replay test location and scenario filter: the golden replay in
  `test-harness/tests/function_baseline_replay.rs`
  (`function_baselines_replay_against_the_mock`) drives
  `function_baseline_replay::replay_document` against the mock sidecar; the
  harness CLI runs the same set with `--replay`.
- `PENDING_REPLAY` entries this spec adds: **none**. Every flex/portable
  scenario auto-pends because `SQLRowCount` is in `KNOWN_CALLS` but not in
  `SUPPORTED_CALLS`; `classify_scenario` reports the "no replay mapping" reason.
  `row_count_null_handle` is `dm` and is excluded by policy.
- Assertions: `step_matches` over the steps above; setup steps are skipped.
  `row_count_for_select` and `row_count_after_non_query` assert the captured
  `-1`, and `row_count_empty_result_set` asserts the captured `0`.
- Fixture-commit totals against the mock over the 148 catalog scenarios:
  **101 passed, 22 pending (4 explicit + 18 auto-pending), 25 excluded by
  policy** (capture-only or `dm`), 0 failed. The golden pin in
  `replayable_scenarios_are_the_expected_set` is unchanged by this fixture: the
  existing `row_count_for_select` and the seven new portable `row_count_*`
  scenarios all auto-pend on the unimplemented `SQLRowCount` call.
- Mock readiness: `set nocount on` (zero-column demo) and
  `select customer_id from customers where 1 = 0` (empty-result case) already
  exist, and the failed execute already fails on the `FAIL` marker, so the
  implementation commit needs no mock change. `SQLRowCount` reads host-local
  state, so the mock's result shape is irrelevant beyond the execute succeeding.
- When the coder adds the mapping and the entrypoint matches the capture, the
  eight `row_count_*` scenarios (the existing `row_count_for_select` plus the
  seven new portable ones) should replay green and join the golden pin
  (101 -> 109). If any one deviates, do not delete a matched field: add it to
  `PENDING_REPLAY` with the deviation reason and record it in
  `docs/deferred.md`.

Per-scenario outcome:

| Scenario | Classification | Outcome |
|---|---|---|
| `row_count_for_select` | flex / portable | auto-pending on `SQLRowCount`; green once mapped if a successful SELECT reports -1. |
| `row_count_before_execute` | flex / portable | auto-pending; green if a never-executed statement is `HY010`. |
| `row_count_after_close_cursor` | flex / portable | auto-pending; green if the post-close call is `HY010`. |
| `row_count_after_free_stmt_close` | flex / portable | auto-pending; green if the post-close call is `HY010`. |
| `row_count_after_failed_execute` | flex / portable | auto-pending; green if a failed execute leaves the statement unexecuted (`HY010`). |
| `row_count_after_non_query` | flex / portable | auto-pending; green if the successful non-query reports -1. |
| `row_count_empty_result_set` | flex / portable | auto-pending; green if the zero-row SELECT reports 0. |
| `row_count_after_disconnect` | flex / portable | auto-pending; green if D1 invalidation is `SQL_INVALID_HANDLE` with no diagnostic. |
| `row_count_null_handle` | flex / dm | never replayed: the Driver Manager screens the null handle; reference-only. |

## Conflicts / pending

- **Zero-row SELECT — resolved to follow the capture.** The capture returns `0`
  for `where 1 = 0` while the non-empty SELECT and the non-query return `-1`.
  The decision is to follow the capture: the host detects an empty initial
  result page at execute time and caches `0`. ADR 0003 section 6 and the roadmap
  are updated by the architect to match; `docs/deferred.md` records the
  resolution.
- **Null `RowCountPtr` is undefined and omitted.** The reference defines no
  behavior for a null output pointer; no scenario was added and the host guards
  the pointer. This matches the `SQLNumResultCols`/`SQLDescribeCol` treatment of
  undefined output pointers.
- **Searched-DML counts are deferred.** They need `OperationResponse` to express
  `SQL_NO_DATA`/`SQL_SUCCESS_WITH_INFO`; ADR 0003 section 6 and
  `docs/deferred.md` track the response-shape dependency, and no DML scenario is
  added until it lands.
- **The prepared state is not separately captured.** The reference requires an
  execute before `SQLRowCount`, so prepared-but-not-executed is the same `HY010`
  as never-executed. Prepared-then-executed coverage belongs to the
  `SQLPrepare`/`SQLExecute` PR.
- **No timeout/cancel test.** `SQLRowCount` reads host-local state and sends
  nothing to the sidecar, so issue #1 and ADR 0002 do not apply.
