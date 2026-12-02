# SQLAllocHandle(STMT) connected-connection gate (Phase 0)

This spec covers the `SQLAllocHandle(SQL_HANDLE_STMT)` connected-connection
gate. The captures are checked in. `SQLFreeStmt`, `SQLPrepare`, and
`SQLExecute` are outside this slice.

## Reference

- SQLAllocHandle:
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlallochandle-function?view=sql-server-ver17

The reference states that "The connection process must be completed
successfully (and the connection must be open) for the driver to allocate a
statement or descriptor handle." Allocating `SQL_HANDLE_STMT` / `SQL_HANDLE_DESC`
on a connection that is not open returns `SQL_ERROR` with `08003` (the
Driver-Manager row). Multiple statement handles per connection are allowed;
ODBC imposes no allocation limit, though a driver may return `HY014`.
Descriptor handles are out of Phase 0 scope; the same rule applies when they
land.

## Scenarios

Both scenarios are `replay == "flex"`, `portability == "portable"`:

- `alloc_stmt_on_allocated_connection` — allocate the environment, set the
  ODBC version, allocate a DBC but do not connect it, then allocate a statement
  on it. Setup steps: `alloc_env`, `set_env_attr`, `alloc_dbc`; asserted step:
  `alloc_stmt`.
- `alloc_stmt_after_disconnect` — connect successfully, `SQLDisconnect`, then
  allocate a statement under the still-allocated but now disconnected DBC. Setup
  steps: `alloc_env`, `set_env_attr`, `alloc_dbc`, `connect`; asserted steps:
  `disconnect`, `alloc_stmt`.

Not replayed by this function (policy, not scope): `alloc_stmt_with_null_output`,
`free_stmt_drop_then_use`, and `free_handle_stmt_double_free` are
`portability == "dm"` — the Driver Manager screens them before the driver sees
the call.

Future work outside this slice: the `free_stmt_*` scenarios and the
`prepare_*` / `execute_*` scenarios belong to `SQLFreeStmt` and
`SQLPrepare`/`SQLExecute`. `free_stmt_close_with_open_cursor` additionally needs
the execute/fetch happy path to produce a cursor.

## Expected outcomes

From `test-data/expected/function-baselines.json`:

| Scenario | Step id | Call | Return | SQLSTATE | Match |
|---|---|---|---|---|---|
| `alloc_stmt_on_allocated_connection` | `alloc_stmt` | `SQLAllocHandle(SQL_HANDLE_STMT, dbc)` | `SQL_ERROR` | `08003` | return, sql_state |
| `alloc_stmt_after_disconnect` | `disconnect` | `SQLDisconnect(dbc)` | `SQL_SUCCESS` | — | return, sql_state |
| `alloc_stmt_after_disconnect` | `alloc_stmt` | `SQLAllocHandle(SQL_HANDLE_STMT, dbc)` | `SQL_ERROR` | `08003` | return, sql_state |

In both scenarios the `alloc_stmt` step's captured diagnostic is
`[Microsoft][ODBC Driver Manager] Connection not open`.

## Replay plan

- `DriverApi` methods needed: `alloc_handle(SQL_HANDLE_STMT, dbc)`,
  `disconnect(dbc)`; the setup steps use `alloc_handle(ENV/DBC)`,
  `set_env_attr`, and `driver_connect`.
- Replay test location: the `function_baseline_replay` coverage/test in
  `test-harness/tests` drives the harness replay runner; per-function replay
  filters go through the harness CLI (`--replay`) or a focused conformance test.
- `PENDING_REPLAY`: the fixture commit added `alloc_stmt_after_disconnect` (the
  already-captured `alloc_stmt_on_allocated_connection` was pending before it)
  because the host allocated a statement on a connection that is not open. The
  implementation commit removed both entries and added both names to the golden
  set in `replayable_scenarios_are_the_expected_set`
  (`test-harness/src/function_baseline_replay.rs`); the fixture commit left that set unchanged
  because both scenarios were pending. Both scenarios now replay green.
- Assertions: `step_matches` over the steps above; setup steps are skipped.
- The driver already exports `SQLAllocHandle`, so the red replay tests for the
  gate need no new export.

## Conflicts / pending

- **Driver-Manager origin of the captured `08003`.** The captured diagnostic
  message is the Driver Manager's ("[Microsoft][ODBC Driver Manager] Connection
  not open"); the capture heuristic records `origin: "driver"`, which is wrong
  (see the replay policy). D1 adopts the gate in the host anyway so direct-FFI
  callers see `08003`; under a real DM the manager also checks. This is a
  deliberate adoption, not a conflict.
- **No timeout/cancel test.** Statement-scoped requests serialize on the
  environment transport; the per-request deadline and cancellation are deferred
  to #1 (ADR 0002, DoD #10).
- The `free_stmt_close_*` scenarios need the Phase 0 execute/fetch happy path
  to produce a cursor; implement them after `SQLFetch` and `SQLFreeStmt` land.
