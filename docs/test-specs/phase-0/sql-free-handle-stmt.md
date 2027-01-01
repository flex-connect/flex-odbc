# SQLFreeHandle(SQL_HANDLE_STMT) (Phase 0)

This spec covers freeing a statement handle with
`SQLFreeHandle(SQL_HANDLE_STMT, stmt)`. The new host behavior in this slice is
a best-effort `free_stmt` notification to the sidecar before the local free;
the notification is internal and is not observable in a SQL Server capture.
`SQLFreeStmt` options (`SQL_CLOSE`, `SQL_UNBIND`, `SQL_RESET_PARAMS`,
`SQL_DROP`) are outside this slice. Disconnect invalidation (D1) belongs to the
`SQLExecDirect` work and is not covered here.

## Reference

- SQLFreeHandle:
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlfreehandle-function?view=sql-server-ver17

The reference states that `SQLFreeHandle` with `HandleType = SQL_HANDLE_STMT`
frees all resources allocated by `SQLAllocHandle(SQL_HANDLE_STMT, ...)`; "When
an application calls SQLFreeHandle to free a statement that has pending
results, the pending results are deleted." On success it returns `SQL_SUCCESS`;
on failure `SQL_ERROR` (with the handle still valid) or `SQL_INVALID_HANDLE`.
The statement-free path has no reference-only failure state that this slice
asserts.

## Scenarios

Both scenarios are `replay == "flex"`, `portability == "portable"`:

- `free_handle_stmt` — connect, allocate one statement, then call
  `SQLFreeHandle(SQL_HANDLE_STMT, stmt)` on the connected statement. Setup
  steps: `alloc_env`, `set_env_attr`, `alloc_dbc`, `connect`, `alloc_stmt`;
  asserted step: `free_stmt_stmt`.
- `free_handle_stmt_with_open_cursor` — connect, allocate one statement,
  `SQLExecDirect` the customer select, `SQLFetch` one row, then
  `SQLFreeHandle(SQL_HANDLE_STMT, stmt)`. Setup steps: `alloc_env`,
  `set_env_attr`, `alloc_dbc`, `connect`, `alloc_stmt`; asserted steps:
  `exec_direct`, `fetch`, `free_stmt_stmt`. This proves that freeing a
  statement with an open cursor and pending results succeeds and discards the
  results.

Not replayed by this function (policy, not scope): `free_handle_stmt_double_free`
and `invalid_handle_free` are `portability == "dm"` — the Driver Manager
screens the second/changed handle before the driver sees the call. The
after-disconnect free path is not added because D1 (disconnect invalidation)
is not on `main`, and no second-statement or `SQLFreeStmt`-option scenario is
part of this slice.

## Expected outcomes

From `test-data/expected/function-baselines.json`:

| Scenario | Step id | Call | Return | SQLSTATE | Match |
|---|---|---|---|---|---|
| `free_handle_stmt` | `free_stmt_stmt` | `SQLFreeHandle(SQL_HANDLE_STMT, stmt)` | `SQL_SUCCESS` | — | return |
| `free_handle_stmt_with_open_cursor` | `exec_direct` | `SQLExecDirect(stmt, "select customer_id, name from customers order by customer_id")` | `SQL_SUCCESS` | — | return |
| `free_handle_stmt_with_open_cursor` | `fetch` | `SQLFetch(stmt)` | `SQL_SUCCESS` | — | return |
| `free_handle_stmt_with_open_cursor` | `free_stmt_stmt` | `SQLFreeHandle(SQL_HANDLE_STMT, stmt)` | `SQL_SUCCESS` | — | return |

The setup `connect` step returns `SQL_SUCCESS_WITH_INFO` with the SQL Server
`01000` informational records (changed database/language); it is `role:
"setup"` and matched only on `return`. No SQL Server message text or native
error is asserted by this slice.

## Replay plan

- `DriverApi` methods needed: `free_handle(SQL_HANDLE_STMT, stmt)`; the setup
  steps already use `alloc_handle(ENV/DBC/STMT)`, `set_env_attr`, and
  `driver_connect`. The open-cursor scenario additionally needs
  `exec_direct(stmt, sql)` and `fetch(stmt)`, which do not exist on `main`.
- Replay test location and scenario filter: the `function_baseline_replay` coverage test
  in `test-harness/tests/function_baseline_replay.rs` drives
  `function_baseline_replay::replay_document` over the checked-in baselines against the mock
  sidecar; the harness CLI runs the whole replay with `--replay`, or a focused
  conformance test can call `function_baseline_replay::replay_scenario` for one scenario.
- `PENDING_REPLAY`:
  - `free_handle_stmt` — **green in the fixture commit; no entry.** Every
    step it uses is already mapped and the host already returns `SQL_SUCCESS`
    for the local statement free, so it was added to the golden set pin in
    `replayable_scenarios_are_the_expected_set`
    (`test-harness/src/function_baseline_replay.rs`), which now lists 12 names. Do not add a
    `PENDING_REPLAY` entry for it.
  - `free_handle_stmt_with_open_cursor` — **auto-pending, no explicit entry.**
    `classify_scenario` marks it pending because `SQLExecDirect` and
    `SQLFetch` have no replay mapping yet. The coverage test requires no
    `PENDING_REPLAY` entry for a scenario that is pending on an unmapped call.
- Assertions: `step_matches` over the steps above; setup steps are skipped.
- Expected fixture-commit totals: 12 passed, 32 pending, 0 failed.

### Internal `free_stmt` notification

The host's best-effort `free_stmt` notification to the sidecar is not visible
to a SQL Server capture: the capture sees only the local `SQLFreeHandle`
return. This spec therefore does not assert the notification. The coder's
conformance test asserts it instead by observing the mock sidecar's recorded
request for the free (a `free_stmt` with the connection and statement ids)
before the local free. The SQL Server capture remains the oracle for the
entrypoint's return code only.

## Conflicts / pending

- No reference-vs-capture conflict: SQL Server returns `SQL_SUCCESS` for both
  frees, matching the reference's success path and its statement that pending
  results are deleted.
- `free_handle_stmt_with_open_cursor` stays pending until `SQLExecDirect` and
  `SQLFetch` land; it is not a deviation and needs no `docs/archive/deferred.md`
  entry.
