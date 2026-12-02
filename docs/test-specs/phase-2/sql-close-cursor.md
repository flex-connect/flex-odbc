# SQLCloseCursor (Phase 2)

This spec covers `SQLCloseCursor`, the cursor-state paths it distinguishes from
`SQLFreeStmt(SQL_CLOSE)`, and the invalid, stale, and disconnected statement
states. The behavior is captured from `odbc32.dll` (the Windows Driver Manager)
against the SQL Server driver (`SQLSRV32.DLL` 10.00.26100, DBMS 16.00.4245); the
fixture is the Phase 0a capture batch plus seven scenarios appended to the end
of the `Statement` domain list by this fixture commit. No flex-odbc
implementation exists yet; every outcome below is the captured SQL Server /
Driver Manager behavior.

Per D19 this function is minimum-viable and wire-neutral: closing the cursor is
host-local and sends nothing to the sidecar. No protocol change is proposed.

## Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlclosecursor-function?view=sql-server-ver17
- Related: [SQLFreeStmt](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlfreestmt-function?view=sql-server-ver17),
  [SQLFetch](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlfetch-function?view=sql-server-ver17),
  [SQLExecDirect](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlexecdirect-function?view=sql-server-ver17)

Signature:

```c
SQLRETURN SQLCloseCursor(SQLHSTMT StatementHandle);
```

`StatementHandle` is the only argument. The reference returns
`SQL_SUCCESS`, `SQL_SUCCESS_WITH_INFO`, `SQL_ERROR`, or
`SQL_INVALID_HANDLE`.

## Cursor-state semantics

The reference defines the difference from `SQLFreeStmt(SQL_CLOSE)` precisely:

- `SQLCloseCursor` closes the cursor opened on the statement and discards
  pending results.
- If **no cursor is open**, `SQLCloseCursor` returns `SQL_ERROR` with SQLSTATE
  `24000` (invalid cursor state). This is the distinguishing path.
- `SQLFreeStmt(SQL_CLOSE)` with no cursor open has **no effect** for the
  application and returns `SQL_SUCCESS`; the contrast is pinned by
  `free_stmt_close_without_cursor` versus `close_cursor_without_cursor`.
- A cursor is open once a statement that produces a result set has executed,
  before the first `SQLFetch` (`close_cursor_after_execute`).
- Closing discards the cursor, so a second close is `24000`
  (`close_cursor_twice`).
- A closed statement is still prepared/executable: executing the same SQL again
  opens a new cursor (`close_cursor_then_execute`).

## Return codes and SQLSTATEs

The reference SQLSTATE table lists `01000` (success with info), `24000`
(invalid cursor state, ODBC 3.*x* drivers only), `HY000`, `HY001`, `HY010`
(function sequence, all `(DM)` async/data-at-execution cases), `HY013`, `HY117`,
`HYT01`, and `IM001`.

Only these are reachable in this host slice and captured here:

- `SQL_SUCCESS` with no cursor open — impossible for `SQLCloseCursor`; success
  requires an open cursor.
- `SQL_ERROR` / `24000` — no cursor open (never executed, or already closed).
- `SQL_INVALID_HANDLE` — null, freed/stale, or disconnected statement handle.

`01000`/`HY000`/`HY001`/`HY010`/`HY013`/`HY117`/`HYT01`/`IM001` are not
asserted: the host has no async, data-at-execution, suspended-transaction, or
unsupported-function path, and no capture produced them for this entrypoint.

`24000` versus `HY010` is the important boundary. A closed (or never-opened)
cursor is `24000` for `SQLCloseCursor`; a later `SQLFetch` on that statement is
`SQL_ERROR`/`HY010` (the host's existing fetch path, pinned by
`close_cursor_then_fetch`). The two functions must not be conflated.

## Handle and connection validation

`SQLCloseCursor` takes only a statement handle. The host must implement the
same validation as the other statement entrypoints (D1):

- A null, foreign, or freed handle is `SQL_INVALID_HANDLE`. Direct-FFI callers
  (the ABI tests and the harness) call the DLL without the Driver Manager, so
  the host's `from_handle`/`get_stmt` check must produce this itself.
- A statement whose connection was disconnected is `SQL_INVALID_HANDLE`: D1
  says `SQLDisconnect` invalidates the connection's live statement handles.
  This is `close_cursor_after_disconnect`, the same rule as
  `free_stmt_after_disconnect`.

In the capture, the null-handle and after-free paths are screened by the
Driver Manager before the SQL Server driver sees them (the capture tool's
`origin` is `dm` and there are no diagnostics). The after-disconnect path also
records `origin: "dm"` with no diagnostics, but that is a capture-tool
artifact: `ScenarioContext.Origin` labels every `SQL_INVALID_HANDLE` as `dm`
without distinguishing the caller. Per D1 and the `SQLFreeStmt` precedent the
host implements the disconnected case locally and the scenario is classified
flex/portable, so it replays against the mock.

## Statement state after close

Closing discards the statement's buffered cursor state. The host's statement
already models this as `Statement::cursor` (`Mutex<Option<Cursor>>`), which
`SQLExecDirect` and `SQLFreeStmt(SQL_CLOSE)` set to `None`:

- `SQLCloseCursor` with `cursor: Some(_)` sets it to `None` and returns
  `SQL_SUCCESS`.
- `SQLCloseCursor` with `cursor: None` returns `SQL_ERROR`/`24000` and leaves
  it `None`.
- `SQLFetch` afterwards finds no cursor and returns `SQL_ERROR`/`HY010`
  (existing behavior).
- `SQLExecDirect` on the same statement replaces the cursor and succeeds, so
  the statement is re-executable.

The cursor mutex is held only to inspect and clear the state; there is no
sidecar round trip and no object lock is held across I/O.

## Sidecar cursor state (D19, wire neutrality)

`SQLCloseCursor` is host-local and **sends nothing to the sidecar**. This is
the deliberate D19 decision. It has the same consequence already recorded for
`SQLFreeStmt(SQL_CLOSE)` in `docs/deferred.md`
("SQL_CLOSE does not release sidecar cursor state"): a sidecar-side pending
page or cursor survives until the next execute, `SQL_DROP`/`SQLFreeHandle`, or
disconnect. The host is the only thing that advances the sidecar cursor, so the
retained state is unreachable and bounded to one page today. A real backend's
server-side cursor or locks could outlive the close; that remains the
deferred decision, and this function's PR does not add a close-cursor wire
message. The coder must not propose a protocol change for this function.

## Scenarios

All scenarios are Phase 2. `replay`/`portability` are the authored
classification; see the replay plan for each one's outcome.

Existing (Phase 0a), reused by this spec:

- `close_cursor_then_fetch` (flex / portable) — execute, fetch one row, close
  the cursor, then fetch; proves the close succeeds with an open cursor and a
  later `SQLFetch` is `SQL_ERROR`/`HY010`.

Added by this fixture commit (appended after `free_stmt_after_disconnect`):

- `close_cursor_without_cursor` (flex / portable) — close with no cursor ever
  opened; proves `SQL_ERROR`/`24000`, not the `SQLFreeStmt(SQL_CLOSE)` success.
- `close_cursor_after_execute` (flex / portable) — execute a select, then close
  before any fetch; proves the cursor is open as soon as the result set exists.
- `close_cursor_twice` (flex / portable) — execute, fetch, close (`SQL_SUCCESS`),
  then close again; proves the cursor state is discarded and the second close
  is `24000`.
- `close_cursor_then_execute` (flex / portable) — execute, fetch, close, then
  execute the same SQL again; proves the statement is re-executable and opens a
  new cursor.
- `close_cursor_after_disconnect` (flex / portable) — connect, allocate a
  statement, disconnect, then close; D1 makes the call `SQL_INVALID_HANDLE`.
- `close_cursor_invalid_handle` (flex / dm) — `SQLCloseCursor(NULL)`; the
  Driver Manager returns `SQL_INVALID_HANDLE`. Reference-only.
- `close_cursor_after_free` (flex / dm) — free the statement with
  `SQLFreeHandle(SQL_STMT)`, then call `SQLCloseCursor` on the stale handle;
  the Driver Manager returns `SQL_INVALID_HANDLE`. Reference-only.

The capture helper `ScenarioContext.CloseCursor` now records the actual handle
name (`"stmt"`/`"null"`) instead of hard-coding `"stmt"`. This changes no
existing capture: `close_cursor_then_fetch` passes the live statement, whose
name is `"stmt"`, and the checked-in scenario for it is byte-identical.

A statement that executes **without producing a result set** (for example
`SET NOCOUNT ON`) was considered and not added. The reference requires `24000`
for it (no cursor is open), which is the same assert as
`close_cursor_without_cursor`; the missing piece is only distinguishing "never
executed" from "executed with no result set" host-side, and both must return
`24000`. The mock sidecar's `exec_direct` always returns a demo result page for
SQL it does not recognize, so such a scenario could not replay green without a
harness/mock capability change, which is outside a baseline-only fixture
commit. The existing `docs/deferred.md` item on `SQLFetch`/`SQLGetData`
conflating the two states owns that distinction; `SQLCloseCursor` collapses
them by design.

## Expected outcomes

From `test-data/expected/function-baselines.json`. Only a scenario's own
`role: "assert"` steps are matched; setup steps are skipped by the matcher. The
setup `connect` step in every scenario returns `SQL_SUCCESS_WITH_INFO` with the
SQL Server `01000` informational records and is matched only on `return`.

| Scenario | Step id | Call | Return | SQLSTATE | Match |
|---|---|---|---|---|---|
| `close_cursor_without_cursor` | `close_cursor` | `SQLCloseCursor(stmt)` with no cursor | `SQL_ERROR` | `24000` | return, sql_state |
| `close_cursor_after_execute` | `exec_direct` | `SQLExecDirect(stmt, "select customer_id from customers order by customer_id")` | `SQL_SUCCESS` | — | return |
| `close_cursor_after_execute` | `close_cursor` | `SQLCloseCursor(stmt)` before any fetch | `SQL_SUCCESS` | — | return |
| `close_cursor_twice` | `exec_direct` | `SQLExecDirect(stmt, "select customer_id from customers order by customer_id")` | `SQL_SUCCESS` | — | return |
| `close_cursor_twice` | `fetch` | `SQLFetch(stmt)` | `SQL_SUCCESS` | — | return |
| `close_cursor_twice` | `close_cursor` | first `SQLCloseCursor(stmt)` | `SQL_SUCCESS` | — | return |
| `close_cursor_twice` | `close_cursor_2` | second `SQLCloseCursor(stmt)` | `SQL_ERROR` | `24000` | return, sql_state |
| `close_cursor_then_execute` | `exec_direct` | `SQLExecDirect(stmt, "select customer_id from customers order by customer_id")` | `SQL_SUCCESS` | — | return |
| `close_cursor_then_execute` | `fetch` | `SQLFetch(stmt)` | `SQL_SUCCESS` | — | return |
| `close_cursor_then_execute` | `close_cursor` | `SQLCloseCursor(stmt)` | `SQL_SUCCESS` | — | return |
| `close_cursor_then_execute` | `exec_direct_2` | `SQLExecDirect(stmt, ...)` after the close | `SQL_SUCCESS` | — | return |
| `close_cursor_after_disconnect` | `disconnect` | `SQLDisconnect(dbc)` | `SQL_SUCCESS` | — (null) | return, sql_state |
| `close_cursor_after_disconnect` | `close_cursor` | `SQLCloseCursor(stmt)` after the disconnect | `SQL_INVALID_HANDLE` | — | return, sql_state |
| `close_cursor_invalid_handle` | `close_cursor` | `SQLCloseCursor(NULL)` | `SQL_INVALID_HANDLE` | — | return |
| `close_cursor_after_free` | `free_stmt_stmt` | `SQLFreeHandle(SQL_HANDLE_STMT, stmt)` | `SQL_SUCCESS` | — | return |
| `close_cursor_after_free` | `close_cursor` | `SQLCloseCursor(stmt)` after the free | `SQL_INVALID_HANDLE` | — | return |
| `close_cursor_then_fetch` | `exec_direct` | `SQLExecDirect(stmt, "select customer_id from customers order by customer_id")` | `SQL_SUCCESS` | — | return |
| `close_cursor_then_fetch` | `fetch` | `SQLFetch(stmt)` | `SQL_SUCCESS` | — | return |
| `close_cursor_then_fetch` | `close_cursor` | `SQLCloseCursor(stmt)` | `SQL_SUCCESS` | — | return |
| `close_cursor_then_fetch` | `fetch_2` | `SQLFetch(stmt)` after the close | `SQL_ERROR` | `HY010` | return |

Captured (unmatched) detail:

- The `24000` steps record the message
  `[Microsoft][ODBC SQL Server Driver]Invalid cursor state` with
  `origin: "driver"` and native error `0`. The message is advisory and is not
  matched.
- The `SQL_INVALID_HANDLE` steps record no diagnostics and no SQLSTATE.
  `close_cursor_after_disconnect` matches `sql_state` and the capture records
  none, so the host must also leave no diagnostic state for the invalid handle.
- `close_cursor_then_fetch` / `fetch_2` records `HY010` with the message
  `[Microsoft][ODBC Driver Manager] Function sequence error`; that step matches
  only `return` because the `SQLFetch` capture call does not take a match
  policy.

## Replay plan

- `DriverApi` methods needed: a new `close_cursor(stmt)` method on the
  `DriverApi` trait and a `SQLCloseCursor` arm in
  `test-harness/src/function_baseline_replay.rs::execute_step`. The runner must
  read the `handle` argument through `ReplayState::handle`, so `"stmt"` maps
  to the live statement and `"null"` to a null pointer (the `dm` scenarios are
  policy-excluded, but the mapping should still be explicit). `SQLCloseCursor`
  must also be added to `SUPPORTED_CALLS` when the entrypoint lands.
- Replay test location and scenario filter: the golden replay in
  `test-harness/tests/function_baseline_replay.rs`
  (`function_baselines_replay_against_the_mock`) drives
  `function_baseline_replay::replay_document` against the mock sidecar; the
  harness CLI runs the same set with `--replay`.
- `PENDING_REPLAY` entries this spec adds: **none**. Every flex/portable close
  scenario is auto-pending because `SQLCloseCursor` is in `KNOWN_CALLS` but not
  in `SUPPORTED_CALLS`; `classify_scenario` reports that reason. No explicit
  entry is needed until a mapping exists and behaves differently from the
  capture.
- Assertions: `step_matches` over the steps above; setup steps are skipped.
- Golden set now: unchanged at the 34 names pinned in
  `replayable_scenarios_are_the_expected_set`. Fixture-commit totals against
  the mock over the 75 catalog scenarios: **34 passed, 3 explicit pending, 24
  auto-pending, 14 excluded by policy** (capture-only or `dm`).
- When the coder adds the `close_cursor` mapping and the entrypoint matches the
  capture, the six flex/portable close-cursor scenarios should replay green and
  join the golden pin (34 -> 40): `close_cursor_then_fetch`,
  `close_cursor_without_cursor`, `close_cursor_after_execute`,
  `close_cursor_twice`, `close_cursor_then_execute`, and
  `close_cursor_after_disconnect`. If any one deviates, do not delete a
  matched field: add it to `PENDING_REPLAY` with the deviation reason and record
  it in `docs/deferred.md`.

Per-scenario outcome:

| Scenario | Classification | Outcome |
|---|---|---|
| `close_cursor_without_cursor` | flex / portable | auto-pending on `SQLCloseCursor`; green once mapped if the host returns `SQL_ERROR`/`24000`. |
| `close_cursor_after_execute` | flex / portable | auto-pending on `SQLCloseCursor`; green once mapped if the cursor is open after execute and the close succeeds. |
| `close_cursor_twice` | flex / portable | auto-pending on `SQLCloseCursor`; green once mapped if the first close succeeds and the second is `24000`. |
| `close_cursor_then_execute` | flex / portable | auto-pending on `SQLCloseCursor`; green once mapped if a close then re-execute succeeds. |
| `close_cursor_after_disconnect` | flex / portable | auto-pending on `SQLCloseCursor`; green once mapped if D1 invalidation makes the close `SQL_INVALID_HANDLE`. |
| `close_cursor_invalid_handle` | flex / dm | never replayed: the Driver Manager screens the null handle; reference-only. |
| `close_cursor_after_free` | flex / dm | never replayed: use after free, screened by the Driver Manager; reference-only. |
| `close_cursor_then_fetch` | flex / portable | auto-pending on `SQLCloseCursor`; green once mapped if the close succeeds and the next fetch is `HY010`. |

## Conflicts / pending

- **No reference-vs-capture conflict.** Every captured return code and SQLSTATE
  matches the reference: close with no cursor is `24000`, close with a cursor
  (before or after fetch) succeeds, a second close is `24000`, re-execute
  succeeds, and null/stale/disconnected handles are `SQL_INVALID_HANDLE`.
- **The `24000` path is not Driver-Manager-screened.** The capture's
  `close_cursor_without_cursor` step has `origin: "driver"` and the message
  `[Microsoft][ODBC SQL Server Driver]Invalid cursor state`. The SQL Server
  driver is ODBC 3.*x*, so the Driver Manager passes `SQLCloseCursor` through
  instead of mapping it to `SQLFreeStmt(SQL_CLOSE)` (the reference notes the
  mapping only applies to ODBC 2.*x* drivers). The host must therefore
  implement `24000` itself for direct-FFI callers; this is the reference
  behavior, not a capture deviation, and it follows the same "implement the
  reference for direct-FFI callers" precedent as the `HY092` option check in
  `SQLFreeStmt`.
- **The invalid/stale handle paths are Driver-Manager-screened.** The null and
  after-free captures are `origin: "dm"` with no diagnostics. The host still
  implements `SQL_INVALID_HANDLE` for direct-FFI callers; the scenarios are
  reference-only (`portability: "dm"`) and never replay.
- **`origin: "dm"` on after-disconnect is a capture-tool artifact.**
  `ScenarioContext.Origin` labels every `SQL_INVALID_HANDLE` as `dm`. The
  scenario is deliberately flex/portable per D1 and the `SQLFreeStmt`
  precedent, so it replays and pins the host's local invalidation check.
- **Wire neutrality and retained sidecar state.** `SQLCloseCursor` sends
  nothing to the sidecar (D19). The sidecar's pending page/cursor is retained
  until the next execute, `SQL_DROP`/`SQLFreeHandle`, or disconnect, exactly as
  for `SQLFreeStmt(SQL_CLOSE)`; the retained state is unreachable and bounded
  to one page. This is the deliberate D19 decision for this PR. The open
  `docs/deferred.md` item "SQL_CLOSE does not release sidecar cursor state"
  remains the place to record or revisit that decision; this spec does not add
  a wire message.
- **Pending on implementation, not a deviation.** The six flex/portable close
  scenarios stay auto-pending until the coder adds the replay mapping and the
  `SQLCloseCursor` entrypoint; no `PENDING_REPLAY` entry or
  `docs/deferred.md` item is needed for them.
- **No timeout/cancel test.** `SQLCloseCursor` does not cross the transport, so
  request deadlines and cancellation remain deferred to #1 (ADR 0002).
