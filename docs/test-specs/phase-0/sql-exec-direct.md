# SQLExecDirect (Phase 0)

This spec covers the Phase 0 `SQLExecDirect` slice. The four new scenarios are
captured from `odbc32.dll` (the Driver Manager) against the SQL Server driver;
the existing `exec_direct_*` scenarios were already in the catalog. No
flex-odbc implementation exists yet, so every outcome below is the captured
SQL Server / Driver Manager behavior.

## Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlexecdirect-function?view=sql-server-ver17

Key reference points used here:

- `StatementText` is the SQL text; `TextLength` is its length in characters.
  A null `StatementText` is `HY009` (marked (DM) in the reference);
  `TextLength <= 0` other than `SQL_NTS` is `HY090` (also marked (DM)).
- The function returns `SQL_SUCCESS`, `SQL_SUCCESS_WITH_INFO`,
  `SQL_NEED_DATA`, `SQL_STILL_EXECUTING`, `SQL_ERROR`, `SQL_NO_DATA`,
  `SQL_INVALID_HANDLE`, or `SQL_PARAM_DATA_AVAILABLE`.
- After a successful `SQLExecDirect` that returns a result set, the statement
  is positioned before the first row; fetching is a later phase.
- Parameters, data-at-execution, arrays of parameters, asynchronous execution,
  and `SQL_NO_DATA` for zero-row searched DML are out of Phase 0 scope.

## Scenarios

Existing (kept; used by this spec):

- `exec_direct_valid_select` (flex / portable) — a valid `SELECT` executed
  directly returns `SQL_SUCCESS`.
- `exec_direct_invalid_sql` (capture-only / server) — an unknown table returns
  the server's `SQL_ERROR`/`42S02`; never replayed.
- `exec_direct_before_connect` (flex / portable) — `SQLDisconnect` invalidates
  live statement handles, so `SQLExecDirect` then returns
  `SQL_INVALID_HANDLE`.
- `execute_after_exec_direct` (flex / portable) — `SQLExecute` after a
  successful `SQLExecDirect` is `SQL_ERROR`/`HY010`.

Added by this fixture commit (appended to the `Statement` domain list after
`free_handle_stmt_with_open_cursor`, so the catalog order is insertion-only):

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

## Replay plan

- `DriverApi` methods needed:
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
  coder adds (`test-harness/tests/statement_exec_direct.rs`) proves
  `TextLength` truncation is carried to the sidecar, so this spec does not
  overclaim what the replay asserts.
- Golden replayable set: **unchanged by this fixture commit.** None of the new
  scenarios joins the golden list yet; the
  `replayable_scenarios_are_the_expected_set` pin in
  `test-harness/src/function_baseline_replay.rs` stays at 12 names and is not edited.
- `PENDING_REPLAY` entries this spec adds: **none**. All new flex/portable
  scenarios are auto-pending because the replay runner has no mapping for
  `SQLExecDirect` (and `SQLPrepare` for `exec_direct_after_prepare`). No
  explicit pending entry is needed until a mapping exists but behaves
  differently from the capture.

Per-scenario outcome for this fixture commit:

| Scenario | Classification | Outcome |
|---|---|---|
| `exec_direct_valid_select` | flex / portable | auto-pending: `SQLExecDirect` has no replay mapping. |
| `exec_direct_invalid_sql` | capture-only / server | never replayed (server object error). |
| `exec_direct_before_connect` | flex / portable | auto-pending on `SQLExecDirect`; also needs the D1 disconnect-invalidation gate. |
| `execute_after_exec_direct` | flex / portable | auto-pending on `SQLExecute` (and `SQLExecDirect`). |
| `exec_direct_empty_string` | flex / portable | auto-pending: `SQLExecDirect` has no replay mapping. |
| `exec_direct_null_sql` | flex / dm | not replayed: the Driver Manager screens a null text pointer before the driver. |
| `exec_direct_explicit_length` | flex / portable | auto-pending: `SQLExecDirect` has no replay mapping. |
| `exec_direct_after_prepare` | flex / portable | auto-pending on `SQLPrepare` (and `SQLExecDirect`). |
| `free_handle_stmt_with_open_cursor` | flex / portable | pending on `SQLFetch`; its `exec_direct` step replays once `exec_direct` is mapped. |
| `free_stmt_close_with_open_cursor` | flex / portable | pending on `SQLFetch`/`SQLFreeStmt`; same note. |
| `num_result_cols_after_execute` | flex / portable | pending on `SQLNumResultCols`; same note. |

Fixture-commit totals against the mock: **12 passed, 35 pending, 0 failed**.

When the coder adds `exec_direct` (and D1 lands with it):

- `exec_direct_valid_select`, `exec_direct_before_connect`,
  `exec_direct_empty_string`, and `exec_direct_explicit_length` replay green
  against the mock. The `replayable_scenarios_are_the_expected_set` pin grows
  from 12 to 16 names by adding exactly those four, and the run becomes
  **16 passed, 31 pending, 0 failed**.
- `exec_direct_before_connect` requires the D1 `SQLDisconnect` statement
  invalidation in the same implementation; keep it out of the golden set if
  that gate does not land.
- `execute_after_exec_direct` stays pending on `SQLExecute`, not on
  `SQLExecDirect` (D8), so it remains outside the golden set.
- `exec_direct_after_prepare` stays pending on `SQLPrepare`.
- `free_handle_stmt_with_open_cursor` stays pending on `SQLFetch` even after
  this function; `free_stmt_close_with_open_cursor` and
  `num_result_cols_after_execute` likewise stay pending on their later
  entrypoints.

## Conflicts / pending

- **D1: `SQLDisconnect` invalidates live statement handles.** In
  `exec_direct_before_connect` the captured `SQLDisconnect` (setup) succeeds
  and the following `SQLExecDirect` returns `SQL_INVALID_HANDLE`; the capture
  heuristic records `origin: "dm"`, but the scenario is deliberately classified
  `portability: "portable"` because the host implements the invalidation so
  direct-FFI callers see it too. The `SQLExecDirect` implementation PR adds
  that gate; until then the scenario stays pending.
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
- **`SQL_NO_DATA` and `SQL_SUCCESS_WITH_INFO` are not representable in Phase 0.**
  The Phase 0 `OperationResponse` carries success/failure plus one SQLSTATE, so
  a zero-row searched `UPDATE`/`DELETE` (`SQL_NO_DATA`) or a successful call
  with an informational state (for example `01S02`) cannot be expressed on the
  wire yet. No such scenario was added; the reference names both outcomes, and
  they are deferred until the response shape can carry them.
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
