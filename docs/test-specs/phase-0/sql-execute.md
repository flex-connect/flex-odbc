# SQLExecute (Phase 0)

This spec covers the ANSI `SQLExecute` slice. The new scenarios are captured
from `odbc32.dll` (the Driver Manager) against the SQL Server driver; no
flex-odbc implementation of `SQLExecute` exists yet, so every outcome below is
the captured SQL Server / Driver Manager behavior.

## Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlexecute-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlprepare-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlclosecursor-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlfreestmt-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlrowcount-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlnumresultcols-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqldescribecol-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlcolattribute-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdata-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlfetch-function?view=sql-server-ver17

Reference-derived rules used here:

- `SQLExecute` executes the statement prepared by `SQLPrepare`, using the
  current parameter values. It returns `SQL_SUCCESS`,
  `SQL_SUCCESS_WITH_INFO`, `SQL_NEED_DATA`, `SQL_STILL_EXECUTING`,
  `SQL_ERROR`, `SQL_NO_DATA`, `SQL_INVALID_HANDLE`, or
  `SQL_PARAM_DATA_AVAILABLE`.
- The statement handle must be prepared. `HY010` (function sequence error) is
  the reference's answer when the handle was not prepared (Driver Manager
  note), which also covers a failed/absent `SQLPrepare` and an
  `SQLExecDirect`-only handle.
- `24000` (invalid cursor state) when a cursor is open on the statement: the
  Driver Manager returns it if `SQLFetch`/`SQLFetchScroll` has not returned
  `SQL_NO_DATA`, and the driver returns it once the fetch has returned
  `SQL_NO_DATA`. Executing a `SELECT` a second time therefore requires
  `SQLCloseCursor` first.
- "To execute a `SELECT` statement more than once, the application must call
  `SQLCloseCursor` before reexecuting the `SELECT` statement." Closing the
  cursor returns the statement to the prepared state, so the prepared IRD
  count and columns are available again and the statement is re-executable.
- `SQLFreeStmt(SQL_CLOSE)` is equivalent to `SQLCloseCursor` except that it has
  no effect (and succeeds) when no cursor is open; a closed cursor is still
  re-executable. A non-query opens no cursor, so its second `SQLExecute` is not
  the `24000` path.
- `SQLExecute` can return any SQLSTATE `SQLPrepare` can, based on when the data
  source evaluates the statement: a driver that cannot return syntax/access
  errors at prepare surfaces them at execute. `execute_prepared_invalid_sql`
  captures that deferred `42S02`.
- `SQLRowCount` reports the count fixed by the execute; `SQLFetch` does not
  change it. For a `SELECT` and other non-DML statements the reference leaves
  the value driver-defined; ADR 0003 section 6 pins the host's interim rule
  (empty initial result page `0`, non-empty `SELECT` `-1`, successful non-query
  `-1`).
- `SQLNumResultCols`, `SQLDescribeCol`, and `SQLColAttribute` are valid in the
  prepared, executed, or positioned state. After an executed prepared
  statement's cursor is closed, the statement is back in the prepared state.
- `SQLFetch`/`SQLGetData` require an executed cursor; the prepared execute
  installs the result metadata and first page exactly like `SQLExecDirect`.
- Parameter markers and the parameter SQLSTATEs are out of this slice (no
  `SQLBindParameter`); the wide form does not exist (`SQLExecute` has no
  `W` entrypoint), and scrollable/positioned fetch is out of scope.

## Scenarios

Existing (kept; used by this spec):

- `prepare_execute_valid_select` (flex / portable) — prepare a SELECT, execute:
  success.
- `execute_before_prepare` (flex / portable) — execute with no prepare is
  `HY010`.
- `execute_after_exec_direct` (flex / portable) — execute after a direct
  execution is `HY010` (the handle is not prepared).
- `double_execute_after_prepare` (flex / portable) — a second execute of a
  SELECT without closing its cursor is `24000` (DM-screened).
- `execute_prepared_invalid_sql` (capture-only / server) — the deferred server
  error is `42S02` at execute.
- `disconnect_with_live_statement` (flex / portable) — after disconnect, the
  prepared statement's execute is `SQL_INVALID_HANDLE`.
- `free_stmt_drop_then_use` (flex / dm) — execute after `SQL_DROP` is
  `SQL_INVALID_HANDLE` (DM-screened).
- `prepare_after_open_cursor`, `prepare_after_open_cursor_no_fetch` (flex / dm)
  — the 24000 cursor-state rules shared with prepare.

Added by this fixture commit (`Scenarios.Execute`, appended to `Catalog.All`
after `Scenarios.Prepare`, so the catalog order is insertion-only):

- `execute_after_close_cursor` (flex / portable) — prepare, execute,
  `SQLCloseCursor`, execute again: the prepared SELECT is re-executable.
- `execute_after_close_fetched` (flex / portable) — same, after fetching one
  row of the cursor.
- `execute_after_free_stmt_close` (flex / portable) — same with
  `SQLFreeStmt(SQL_CLOSE)`.
- `execute_after_exec_direct_then_prepare` (flex / dm) — a direct SELECT
  leaves an unfetched cursor open, so the prepare is `24000` and the following
  execute is `HY010`. The direct statement is **not** replaced (see
  Conflicts).
- `execute_after_exec_direct_non_query` (flex / portable) — a direct
  `set nocount on` opens no cursor, so the prepare replaces the direct
  statement and the execute runs the prepared SELECT.
- `execute_non_query_twice` (flex / portable) — a prepared non-query executes
  twice; the second execute is not `24000`.
- `execute_with_open_cursor_fetched` (flex / dm) — prepare, execute, fetch,
  execute again without closing: `24000` (DM-screened).
- `execute_null_handle` (flex / dm) — `SQLExecute(NULL)` is
  `SQL_INVALID_HANDLE` (DM-screened); the step records the handle as `"null"`.
- `num_result_cols_after_execute_close` (flex / portable) — prepare, execute,
  close, `SQLNumResultCols`: the prepared IRD count (2) is available again
  (resolves the deferred close-cursor IRD item).
- `describe_col_after_execute_close` (flex / portable) — the same sequence for
  `SQLDescribeCol(2)`.
- `col_attribute_after_execute_close` (flex / portable) — the same sequence for
  `SQLColAttribute` (`SQL_DESC_CONCISE_TYPE`, `SQL_DESC_COUNT`).
- `row_count_after_execute` (flex / portable) — prepare a non-empty SELECT,
  execute, `SQLRowCount` is `-1`.
- `row_count_after_execute_empty_result` (flex / portable) — prepare a zero-row
  SELECT, execute, `SQLRowCount` is `0`.
- `row_count_after_execute_non_query` (flex / portable) — prepared
  `set nocount on`, execute, `SQLRowCount` is **0** (see Conflicts).
- `fetch_after_execute_prepared` (flex / portable) — prepare, execute, fetch,
  `SQLGetData` column 1 returns the row (`"1"`), showing the cursor and data
  path work through a prepared execute.
- `execute_empty_string_prepared` (flex / portable) — prepare `""`, execute:
  both succeed; SQL Server raises no deferred error (see Conflicts).

## Expected outcomes

From `test-data/expected/function-baselines.json`. Only the scenario's own
assert steps are asserted; setup steps are skipped by the matcher
(`role: "setup"`). The setup `connect` step returns `SQL_SUCCESS_WITH_INFO`
with the SQL Server `01000` informational records and is matched on `return`
only.

| Scenario | Step | Call | Return | SQLSTATE | Match |
|---|---|---|---|---|---|
| `execute_after_close_cursor` | `prepare` | `SQLPrepare(stmt, select customers)` | `SQL_SUCCESS` | — | return |
| `execute_after_close_cursor` | `execute` | `SQLExecute(stmt)` | `SQL_SUCCESS` | — | return, sql_state |
| `execute_after_close_cursor` | `close_cursor` | `SQLCloseCursor(stmt)` | `SQL_SUCCESS` | — | return, sql_state |
| `execute_after_close_cursor` | `execute_2` | `SQLExecute(stmt)` | `SQL_SUCCESS` | — | return, sql_state |
| `execute_after_close_fetched` | `prepare` | `SQLPrepare(stmt, select customers)` | `SQL_SUCCESS` | — | return |
| `execute_after_close_fetched` | `execute` | `SQLExecute(stmt)` | `SQL_SUCCESS` | — | return, sql_state |
| `execute_after_close_fetched` | `fetch` | `SQLFetch(stmt)` | `SQL_SUCCESS` | — | return |
| `execute_after_close_fetched` | `close_cursor` | `SQLCloseCursor(stmt)` | `SQL_SUCCESS` | — | return, sql_state |
| `execute_after_close_fetched` | `execute_2` | `SQLExecute(stmt)` | `SQL_SUCCESS` | — | return, sql_state |
| `execute_after_free_stmt_close` | `prepare` | `SQLPrepare(stmt, select customers)` | `SQL_SUCCESS` | — | return |
| `execute_after_free_stmt_close` | `execute` | `SQLExecute(stmt)` | `SQL_SUCCESS` | — | return, sql_state |
| `execute_after_free_stmt_close` | `free_stmt_SQL_CLOSE` | `SQLFreeStmt(stmt, SQL_CLOSE)` | `SQL_SUCCESS` | — | return |
| `execute_after_free_stmt_close` | `execute_2` | `SQLExecute(stmt)` | `SQL_SUCCESS` | — | return, sql_state |
| `execute_after_exec_direct_then_prepare` | `exec_direct` | `SQLExecDirect(stmt, select customers)` | `SQL_SUCCESS` | — | return |
| `execute_after_exec_direct_then_prepare` | `prepare` | `SQLPrepare(stmt, select customer ids)` | `SQL_ERROR` | `24000` | return, sql_state |
| `execute_after_exec_direct_then_prepare` | `execute` | `SQLExecute(stmt)` | `SQL_ERROR` | `HY010` | return, sql_state |
| `execute_after_exec_direct_non_query` | `exec_direct` | `SQLExecDirect(stmt, "set nocount on")` | `SQL_SUCCESS` | — | return |
| `execute_after_exec_direct_non_query` | `prepare` | `SQLPrepare(stmt, select customer ids)` | `SQL_SUCCESS` | — | return, sql_state |
| `execute_after_exec_direct_non_query` | `execute` | `SQLExecute(stmt)` | `SQL_SUCCESS` | — | return, sql_state |
| `execute_non_query_twice` | `prepare` | `SQLPrepare(stmt, "set nocount on")` | `SQL_SUCCESS` | — | return |
| `execute_non_query_twice` | `execute` | `SQLExecute(stmt)` | `SQL_SUCCESS` | — | return |
| `execute_non_query_twice` | `execute_2` | `SQLExecute(stmt)` | `SQL_SUCCESS` | — | return, sql_state |
| `execute_with_open_cursor_fetched` | `prepare` | `SQLPrepare(stmt, select customers)` | `SQL_SUCCESS` | — | return |
| `execute_with_open_cursor_fetched` | `execute` | `SQLExecute(stmt)` | `SQL_SUCCESS` | — | return, sql_state |
| `execute_with_open_cursor_fetched` | `fetch` | `SQLFetch(stmt)` | `SQL_SUCCESS` | — | return |
| `execute_with_open_cursor_fetched` | `execute_2` | `SQLExecute(stmt)` | `SQL_ERROR` | `24000` | return, sql_state |
| `execute_null_handle` | `execute` | `SQLExecute(NULL)` | `SQL_INVALID_HANDLE` | — | return |
| `num_result_cols_after_execute_close` | `prepare` | `SQLPrepare(stmt, select customers)` | `SQL_SUCCESS` | — | return |
| `num_result_cols_after_execute_close` | `execute` | `SQLExecute(stmt)` | `SQL_SUCCESS` | — | return, sql_state |
| `num_result_cols_after_execute_close` | `close_cursor` | `SQLCloseCursor(stmt)` | `SQL_SUCCESS` | — | return, sql_state |
| `num_result_cols_after_execute_close` | `num_result_cols` | `SQLNumResultCols(stmt)` | `SQL_SUCCESS` | — | return, result (`columnCount` 2) |
| `describe_col_after_execute_close` | `prepare` | `SQLPrepare(stmt, select customers)` | `SQL_SUCCESS` | — | return |
| `describe_col_after_execute_close` | `execute` | `SQLExecute(stmt)` | `SQL_SUCCESS` | — | return, sql_state |
| `describe_col_after_execute_close` | `close_cursor` | `SQLCloseCursor(stmt)` | `SQL_SUCCESS` | — | return, sql_state |
| `describe_col_after_execute_close` | `describe_col` | `SQLDescribeCol(stmt, 2)` | `SQL_SUCCESS` | — | return, result |
| `col_attribute_after_execute_close` | `prepare` | `SQLPrepare(stmt, select customers)` | `SQL_SUCCESS` | — | return |
| `col_attribute_after_execute_close` | `execute` | `SQLExecute(stmt)` | `SQL_SUCCESS` | — | return, sql_state |
| `col_attribute_after_execute_close` | `close_cursor` | `SQLCloseCursor(stmt)` | `SQL_SUCCESS` | — | return, sql_state |
| `col_attribute_after_execute_close` | `col_attribute` | `SQLColAttribute(stmt, 1, SQL_DESC_CONCISE_TYPE)` | `SQL_SUCCESS` | — | return, result (4) |
| `col_attribute_after_execute_close` | `col_attribute_2` | `SQLColAttribute(stmt, 1, SQL_DESC_COUNT)` | `SQL_SUCCESS` | — | return, result (2) |
| `row_count_after_execute` | `prepare` | `SQLPrepare(stmt, select customers)` | `SQL_SUCCESS` | — | return |
| `row_count_after_execute` | `execute` | `SQLExecute(stmt)` | `SQL_SUCCESS` | — | return |
| `row_count_after_execute` | `row_count` | `SQLRowCount(stmt)` | `SQL_SUCCESS` | — | return, result (`rowCount` -1) |
| `row_count_after_execute_empty_result` | `prepare` | `SQLPrepare(stmt, "select customer_id from customers where 1 = 0")` | `SQL_SUCCESS` | — | return |
| `row_count_after_execute_empty_result` | `execute` | `SQLExecute(stmt)` | `SQL_SUCCESS` | — | return |
| `row_count_after_execute_empty_result` | `row_count` | `SQLRowCount(stmt)` | `SQL_SUCCESS` | — | return, result (`rowCount` 0) |
| `row_count_after_execute_non_query` | `prepare` | `SQLPrepare(stmt, "set nocount on")` | `SQL_SUCCESS` | — | return |
| `row_count_after_execute_non_query` | `execute` | `SQLExecute(stmt)` | `SQL_SUCCESS` | — | return |
| `row_count_after_execute_non_query` | `row_count` | `SQLRowCount(stmt)` | `SQL_SUCCESS` | — | return, result (`rowCount` 0) |
| `fetch_after_execute_prepared` | `prepare` | `SQLPrepare(stmt, select customers)` | `SQL_SUCCESS` | — | return |
| `fetch_after_execute_prepared` | `execute` | `SQLExecute(stmt)` | `SQL_SUCCESS` | — | return, sql_state |
| `fetch_after_execute_prepared` | `fetch` | `SQLFetch(stmt)` | `SQL_SUCCESS` | — | return |
| `fetch_after_execute_prepared` | `get_data` | `SQLGetData(stmt, 1, SQL_C_CHAR, 64)` | `SQL_SUCCESS` | — | return, result (`indicator` 1, `text` `"1"`) |
| `execute_empty_string_prepared` | `prepare` | `SQLPrepare(stmt, "")` | `SQL_SUCCESS` | — | return, sql_state |
| `execute_empty_string_prepared` | `execute` | `SQLExecute(stmt)` | `SQL_SUCCESS` | — | return, sql_state |

Captured detail:

- `num_result_cols_after_execute_close` records `{columnCount: 2}`: the close
  restores the prepared IRD rather than clearing it (the direct-execute
  `num_result_cols_after_close_cursor` is `HY010`).
- `describe_col_after_execute_close` records
  `{name: "name", dataType: "SQL_WVARCHAR", dataTypeCode: -9, columnSize: 64,
  decimalDigits: 0, nullable: 0}`, matching the prepared and executed captures.
- `col_attribute_after_execute_close` records `{value: 4}` for
  `SQL_DESC_CONCISE_TYPE` and `{value: 2}` for `SQL_DESC_COUNT`.
- `fetch_after_execute_prepared` records `{indicator: 1, text: "1"}` for the
  first `customer_id`.
- `execute_after_exec_direct_then_prepare`: the prepare `24000` carries the
  SQL Server driver's `[Microsoft][ODBC SQL Server Driver]Invalid cursor
  state`; the execute `HY010` carries the Driver Manager's
  `[Microsoft][ODBC Driver Manager] Function sequence error`. The capture
  tool's origin heuristic labels both `origin: "driver"`.
- `execute_with_open_cursor_fetched`: the second execute `24000` carries the
  Driver Manager's `Invalid cursor state`.
- `execute_null_handle` records no diagnostic (the DM screens a null handle
  before the driver); the step matches `return` only.

## Replay plan

- `DriverApi` methods needed:
  - `execute(stmt)` — the new mapping for capture call `SQLExecute`, added to
    `SUPPORTED_CALLS` in `test-harness/src/function_baseline_replay.rs` (and
    `KNOWN_CALLS` already contains `SQLExecute`). The mapping resolves the
    step's `args.handle` (`"stmt"` or `"null"`; `"null"` is only used by the
    never-replayed dm scenario) and returns the call's return code, SQLSTATE,
    and diagnostics through the existing runner.
  - Existing mappings used by the execute steps: `alloc_handle`,
    `set_env_attr`, `driver_connect`, `disconnect`, `prepare`, `exec_direct`,
    `free_stmt`, `close_cursor`, `fetch`, `get_data_bytes`,
    `num_result_cols`, `describe_col`, `col_attribute_*`, `row_count`,
    `get_diag_rec`.
- Replay test location: `test-harness/tests/function_baseline_replay.rs`
  (`function_baselines_replay_against_the_mock`), driven by the harness replay
  runner; classification and the golden set live in
  `test-harness/src/function_baseline_replay.rs`.
- Assertions: `step_matches` (only the fields in each step's `match` list;
  setup steps skipped).
- `PENDING_REPLAY` entries this spec adds or removes: **none**. The fixture
  commit leaves the four existing entries
  (`set_env_attr_invalid_attribute`, `connect_empty_connection_string`,
  `diag_rec_iteration`, `get_data_null_repeated`).
- Mock sidecar dependency (coder work, not a fixture change):
  `test-harness/src/bin/mock_sidecar.rs` must execute the query it stored at
  prepare and answer with the same `OperationResponse` shape as `ExecDirect`
  (result metadata plus the first page), support re-execution after close, the
  non-query/empty-statement paths, and return the SQLSTATEs above for the
  error paths. The `SQLPrepare` PR already stores the prepared query and
  returns its metadata.

Per-scenario outcome for this fixture commit (mock replay):

| Scenario | Classification | Outcome |
|---|---|---|
| `execute_after_close_cursor` | flex / portable | auto-pending: `SQLExecute` has no replay mapping. |
| `execute_after_close_fetched` | flex / portable | auto-pending: `SQLExecute` has no replay mapping. |
| `execute_after_free_stmt_close` | flex / portable | auto-pending: `SQLExecute` has no replay mapping. |
| `execute_after_exec_direct_then_prepare` | flex / dm | not replayed (24000 cursor state and DM `HY010`; reference-only). |
| `execute_after_exec_direct_non_query` | flex / portable | auto-pending: `SQLExecute` has no replay mapping. |
| `execute_non_query_twice` | flex / portable | auto-pending: `SQLExecute` has no replay mapping. |
| `execute_with_open_cursor_fetched` | flex / dm | not replayed (DM screens the second execute with `24000`). |
| `execute_null_handle` | flex / dm | not replayed (DM screens the null handle). |
| `num_result_cols_after_execute_close` | flex / portable | auto-pending: `SQLExecute` has no replay mapping. |
| `describe_col_after_execute_close` | flex / portable | auto-pending: `SQLExecute` has no replay mapping. |
| `col_attribute_after_execute_close` | flex / portable | auto-pending: `SQLExecute` has no replay mapping. |
| `row_count_after_execute` | flex / portable | auto-pending: `SQLExecute` has no replay mapping. |
| `row_count_after_execute_empty_result` | flex / portable | auto-pending: `SQLExecute` has no replay mapping. |
| `row_count_after_execute_non_query` | flex / portable | auto-pending: `SQLExecute` has no replay mapping; see Conflicts for the open `0` vs `-1` rule. |
| `fetch_after_execute_prepared` | flex / portable | auto-pending: `SQLExecute` has no replay mapping. |
| `execute_empty_string_prepared` | flex / portable | auto-pending: `SQLExecute` has no replay mapping. |

Fixture-commit totals against the mock: **154 passed, 22 pending, 0 failed**
(176 flex/portable scenarios are policy-admitted; 4 are in `PENDING_REPLAY`;
18 are pending on the unmapped `SQLExecute` — the 5 existing execute scenarios
plus these 13). The golden `replayable_scenarios_are_the_expected_set` list is
unchanged because every new scenario is either not policy-admitted or pending.

### Coder PR (SQLExecute slice) — expected replay outcome

Add the `SQLExecute` mapping and `SUPPORTED_CALLS` entry and teach the mock to
execute. These 18 scenarios then leave the pending set and join the golden set:

- Existing: `prepare_execute_valid_select`, `execute_before_prepare`,
  `execute_after_exec_direct`, `double_execute_after_prepare`,
  `disconnect_with_live_statement`.
- New: `execute_after_close_cursor`, `execute_after_close_fetched`,
  `execute_after_free_stmt_close`, `execute_after_exec_direct_non_query`,
  `execute_non_query_twice`, `num_result_cols_after_execute_close`,
  `describe_col_after_execute_close`, `col_attribute_after_execute_close`,
  `row_count_after_execute`, `row_count_after_execute_empty_result`,
  `row_count_after_execute_non_query`, `fetch_after_execute_prepared`,
  `execute_empty_string_prepared`.

Expected mock result after the coder PR: **172 passed, 4 pending, 0 failed**
(the 22 pending drop by exactly these 18), if every scenario replays green.
`execute_after_exec_direct_then_prepare`, `execute_with_open_cursor_fetched`,
and `execute_null_handle` remain reference-only. If a scenario is red against
the mock, add it to `PENDING_REPLAY` with the deviation reason and record the
deviation in `docs/archive/deferred.md`; do not delete a `match` field to make it pass.

The close-cursor metadata scenarios are the contract for restoring the
prepared IRD; `row_count_after_execute_non_query` depends on the open row-count
decision below.

## Conflicts / pending

- **`execute_after_exec_direct_then_prepare` does not show replacement.** The
  plan described the prepare as replacing the direct statement. The capture is
  `SQL_ERROR`/`24000` because the direct SELECT left an unfetched cursor open,
  and the following execute is `SQL_ERROR`/`HY010` because the handle was never
  prepared. This agrees with the [SQLPrepare
  reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlprepare-function?view=sql-server-ver17)
  (24000, "cursor open, `SQLFetch` not called") and the existing
  `prepare_after_exec_direct` capture. The scenario is kept as captured and is
  flex/dm (reference-only). Replacement is covered separately by
  `execute_after_exec_direct_non_query`, where the direct non-query opens no
  cursor and the prepare succeeds.
- **Prepared non-query `SQLRowCount` is 0, not the planned -1.** The capture is
  `SQL_SUCCESS` with `rowCount` 0 (re-captured twice, stable); the direct
  `row_count_after_non_query` (`SQLExecDirect` of the same `set nocount on`)
  is `-1`. The [SQLRowCount
  reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlrowcount-function?view=sql-server-ver17)
  leaves non-DML counts driver-defined. Decision (architect): follow each
  capture — a successful prepared non-query `SQLExecute` reports 0, and a
  successful direct non-query stays -1. The host sets 0 when `SQLExecute`
  succeeds with no page; the `SQLExecDirect` rule is unchanged. The fixture
  pins the captured 0 as flex/portable; `docs/archive/deferred.md` records the
  resolution. Do not change the capture.
- **`execute_empty_string_prepared` does not surface a deferred server
  error.** The plan expected one; both prepare and execute return
  `SQL_SUCCESS`. The reference defines no error for an empty statement, so the
  scenario is flex/portable and pins the success.
- **24000 cursor-state and null/stale-handle paths are reference-only.** Per
  the replay policy, `execute_with_open_cursor_fetched`,
  `execute_after_exec_direct_then_prepare`, `execute_null_handle`, and the
  existing `double_execute_after_prepare` (DM) and `free_stmt_drop_then_use`
  (DM) are flex/dm and never replay. The host behavior for the direct-FFI
  callers is pinned by a host-only test the coder writes: a second execute with
  an open cursor is `24000`, a never-prepared handle is `HY010`, and a null or
  stale handle is `SQL_INVALID_HANDLE`.
- **Close-cursor IRD resolution.** `num_result_cols_after_execute_close`,
  `describe_col_after_execute_close`, and `col_attribute_after_execute_close`
  resolve the `docs/archive/deferred.md` "Closing an executed prepared statement's
  cursor must restore the prepared IRD" item: closing the executed cursor
  returns the statement to the prepared state and the prepared IRD is
  available. The host must restore the prepared IRD on close rather than leave
  an empty executed IRD.
- **Out of scope.** Parameter markers/`SQLBindParameter` (no `?` in any
  scenario), the wide form (`SQLExecute` has no `W` entrypoint), and
  scrollable/positioned fetch. Asynchronous execution stays out of scope.
- **No timeout/cancel test.** Statement requests serialize on the environment
  transport; per-request deadlines and cancellation remain deferred to #1
  (ADR 0002).
