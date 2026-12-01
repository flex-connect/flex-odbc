# SQLAllocHandle(STMT) connected-connection gate + SQLFreeStmt (Phase 0)

This is the pilot spec for the first per-function implementation. It is written
from the captures; no implementation exists yet.

## Reference

- SQLAllocHandle:
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlallochandle-function?view=sql-server-ver17
- SQLFreeStmt:
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlfreestmt-function?view=sql-server-ver17

## Scenarios

- `alloc_stmt_on_allocated_connection` — allocating a statement on a connection
  that is allocated but not connected returns `SQL_ERROR`/`08003`.
- `free_stmt_close_with_open_cursor` — `SQL_CLOSE` after a fetched cursor
  succeeds.
- `free_stmt_close_without_cursor` — `SQL_CLOSE` with no open cursor succeeds.
- `free_stmt_unbind` — `SQL_UNBIND` succeeds.
- `free_stmt_reset_params` — `SQL_RESET_PARAMS` succeeds.
- `free_stmt_invalid_option` — an unknown option is `SQL_ERROR`/`HY092`.

Not replayed by this function (policy, not scope): `alloc_stmt_with_null_output`,
`free_stmt_drop_then_use`, and `free_handle_stmt_double_free` are
`portability == "dm"` — the Driver Manager screens them before the driver sees
the call.

## Expected outcomes

From `test-harness/data/expected/function-baselines.json`, step ids in
`alloc_stmt_on_allocated_connection` and the `free_stmt_*` scenarios:

| Call | Return | SQLSTATE | Match |
|---|---|---|---|
| `alloc_stmt` (assert, unconnected dbc) | `SQL_ERROR` | `08003` | return, sql_state |
| `free_stmt_SQL_CLOSE` (with/without cursor) | `SQL_SUCCESS` | — | return |
| `free_stmt_SQL_UNBIND` | `SQL_SUCCESS` | — | return |
| `free_stmt_SQL_RESET_PARAMS` | `SQL_SUCCESS` | — | return |
| `free_stmt_option(99)` | `SQL_ERROR` | `HY092` | return, sql_state |

## Replay plan

- `DriverApi` methods needed: `alloc_handle(SQL_HANDLE_STMT, dbc)`,
  `free_stmt(stmt, option)`.
- Replay test location: the `function_replay` coverage/test in
  `tests/conformance` drives the harness replay runner; per-function replay
  filters go through the harness CLI (`--replay`) or a focused conformance test.
- `PENDING_REPLAY` entries this spec removes when implemented:
  - `alloc_stmt_on_allocated_connection` — "awaits the D1 08003 gate (Phase 0
    pilot)".
  - the `free_stmt_*` scenarios pending on the missing `SQLFreeStmt` export.
- The driver already exports `SQLAllocHandle`, so the red replay test for the
  gate needs no new export; `SQLFreeStmt` is a new export (the DM passes
  CLOSE/UNBIND/RESET_PARAMS through to it and maps only SQL_DROP to
  `SQLFreeHandle(STMT)` — handle DROP in both paths).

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
  to produce a cursor; implement them after `SQLExecDirect` lands, keeping them
  in `PENDING_REPLAY` until then.
