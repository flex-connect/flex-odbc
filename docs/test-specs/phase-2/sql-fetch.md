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

From `test-data/expected/function-baselines.json` (59 scenarios).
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
reason and a `docs/deferred.md` entry instead.

## Conflicts / pending

- **No reference-vs-capture conflict.** The reference's `HY010` for a
  not-executed statement and `SQL_NO_DATA` for a fetch past the end both match
  the captures. The `HY010` capture is DM-origin text, adopted deliberately by
  the host for direct-FFI callers (the reason the scenario is portable, not
  dm); this follows the precedent recorded for `exec_direct_null_sql`.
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
