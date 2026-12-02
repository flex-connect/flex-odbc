# SQLPrepare (Phase 0)

This spec covers the ANSI `SQLPrepare` slice. `SQLExecute` is the next, separate
PR; it is captured here only to pin the statement state it consumes. The new
scenarios are captured from `odbc32.dll` (the Driver Manager) against the SQL
Server driver. No flex-odbc implementation exists yet, so every outcome below is
the captured SQL Server / Driver Manager behavior.

## Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlprepare-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlexecute-function?view=sql-server-ver17 (context for the prepared state)
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlexecdirect-function?view=sql-server-ver17 (shared argument and sequence behavior)
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlnumresultcols-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqldescribecol-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlcolattribute-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlrowcount-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdata-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlclosecursor-function?view=sql-server-ver17

Key reference points used here:

- `StatementText` is the SQL text; `TextLength` is its length in characters.
  A null `StatementText` is `HY009` (DM); `TextLength <= 0` other than
  `SQL_NTS` is `HY090` (DM). The handle must be a valid statement handle.
- `SQLPrepare` returns `SQL_SUCCESS`, `SQL_SUCCESS_WITH_INFO`,
  `SQL_STILL_EXECUTING`, `SQL_ERROR`, or `SQL_INVALID_HANDLE`. It can return
  any SQLSTATE `SQLExecute` can return, depending on when the data source
  evaluates the statement.
- Preparing replaces the statement associated with the handle: the prepared
  statement can be re-executed with `SQLExecute` until it is freed or the handle
  is used in `SQLPrepare`, `SQLExecDirect`, or a catalog function. The reference
  also lists `24000` (invalid cursor state) when a cursor is open on the handle,
  both after `SQLFetch`/`SQLFetchScroll` and before either is called (both
  marked (DM)). A new prepare is therefore not permitted over an open cursor;
  the cursor must be closed first.
- After `SQLPrepare`, the application can request the result-set format:
  `SQLNumResultCols`, `SQLDescribeCol`, and `SQLColAttribute` are valid in the
  prepared state. `SQLNumResultCols` reports the IRD count (0 for a non-query);
  `SQLDescribeCol`/`SQLColAttribute` return `07005` for a prepared non-query
  (except `SQL_DESC_COUNT`), and `HY010` before any prepare/execute.
- Some drivers cannot return syntax or access errors at prepare time; the
  reference tells applications to be ready to handle them at
  `SQLNumResultCols`, `SQLDescribeCol`, `SQLColAttribute`, and `SQLExecute`.
  `SQLRowCount` is `HY010` before `SQLExecute`/`SQLExecDirect`; `SQLGetData`
  is `HY010` when the statement has not executed; `SQLCloseCursor` is `24000`
  when no cursor is open (while `SQLFreeStmt(SQL_CLOSE)` has no effect and
  succeeds).
- Parameter markers (`?`) are allowed in `StatementText`; parameter information
  may be checked at prepare or execute. Parameters are out of this slice: there
  is no `SQLBindParameter`, and no captured scenario uses markers.
- The ANSI entrypoint is implemented; the wide `SQLPrepareW` form is Phase 5.
  The host sends the existing `prepare` request (`connection_id`,
  `statement_id`, `query`) and the sidecar stores the query keyed by
  `(connection_id, statement_id)`; a successful prepare returns
  `OperationResponse.result` for a SELECT so the host installs the IRD.

## Scenarios

Existing (kept; used by this spec):

- `invalid_handle_prepare` (flex / dm) — `SQLPrepare(NULL, "select 1")` is
  `SQL_INVALID_HANDLE`, screened by the Driver Manager.
- `prepare_on_disconnected_connection` (flex / portable) — `SQLDisconnect`
  invalidates the live statement (D1), so a later `SQLPrepare` is
  `SQL_INVALID_HANDLE`.
- `prepare_execute_valid_select` (flex / portable) — prepare then
  `SQLExecute` succeeds.
- `prepare_empty_string` (flex / portable) — a non-null, zero-length
  `StatementText` (`SQL_NTS`) prepares successfully.
- `prepare_null_string` (flex / portable) — a null `StatementText` pointer is
  `SQL_ERROR`/`HY009`.
- `prepare_invalid_sql` (capture-only / server) — preparing an unknown table
  succeeds; SQL Server defers the object error.
- `execute_prepared_invalid_sql` (capture-only / server) — the deferred error
  surfaces as `SQL_ERROR`/`42S02` at `SQLExecute`.
- `execute_before_prepare` (flex / portable) — `SQLExecute` with no prepare is
  `SQL_ERROR`/`HY010`.
- `execute_after_exec_direct` (flex / portable) — `SQLExecute` after a direct
  execution is `SQL_ERROR`/`HY010` (the handle is not prepared).
- `double_execute_after_prepare` (flex / portable) — a second `SQLExecute` of a
  SELECT without closing its cursor is `SQL_ERROR`/`24000`.
- `exec_direct_after_prepare` (flex / portable) — `SQLExecDirect` after a
  prepare succeeds.
- `fetch_before_execute` (flex / portable) — `SQLFetch` after prepare but
  before execute is `SQL_ERROR`/`HY010`.
- `disconnect_with_live_statement` (flex / portable) — after disconnect, the
  prepared statement's `SQLExecute` is `SQL_INVALID_HANDLE`.

Added by this fixture commit (`Scenarios.Prepare`, appended to `Catalog.All`
after `Scenarios.Info`, so the catalog order is insertion-only):

- `prepare_after_exec_direct` (flex / dm) — execute a SELECT directly, then
  prepare another SELECT. The capture is `SQL_ERROR`/`24000`: the unfetched
  direct cursor is still open, so the direct statement is **not** replaced.
  This corrects the plan's expectation that the prepare would replace it; the
  reference's "cursor open, fetch not called" rule applies.
- `prepare_twice` (flex / portable) — two different statements can be prepared
  in sequence on one handle; both succeed.
- `prepare_after_open_cursor` (flex / dm) — prepare + execute + fetch, then
  prepare another statement: `SQL_ERROR`/`24000` (cursor open and fetched).
- `prepare_after_open_cursor_no_fetch` (flex / dm) — prepare + execute, then
  prepare another statement without fetching: `SQL_ERROR`/`24000` (cursor open
  and not fetched).
- `prepare_after_close_cursor` (flex / portable) — execute directly, close the
  cursor, then prepare: succeeds, showing the close returns the statement to a
  preparable state.
- `prepare_explicit_length` (flex / portable) — `TextLength` 8 over
  `SELECT 1 -- ignored`; the call succeeds and the `preparedText` prefix
  documents the length-covered text.
- `prepare_negative_length` (flex / dm) — `TextLength` -5 is
  `SQL_ERROR`/`HY090` from the Driver Manager.
- `prepare_null_handle` (flex / dm) — `SQLPrepare(NULL, ...)` is
  `SQL_INVALID_HANDLE`. The older `invalid_handle_prepare` covers the same
  behavior; this scenario records the handle it passed explicitly as `"null"`.
- `num_result_cols_after_prepare` (flex / portable) — `SQLNumResultCols` in
  the prepared state reports the IRD count 2.
- `num_result_cols_after_prepare_non_query` (flex / portable) — a prepared
  `set nocount on` reports 0 columns.
- `describe_col_after_prepare` (flex / portable) — `SQLDescribeCol` reads the
  prepared IRD: column 2 is `name`, `SQL_WVARCHAR`, size 64, not nullable.
- `col_attribute_after_prepare` (flex / portable) — `SQLColAttribute` reads the
  prepared IRD: `SQL_DESC_CONCISE_TYPE` 4, `SQL_DESC_NAME` `"name"`, and
  `SQL_DESC_COUNT` 2.
- `row_count_after_prepare` (flex / portable) — `SQLRowCount` prepared but not
  executed is `SQL_ERROR`/`HY010`: there is no executed count.
- `get_data_after_prepare` (flex / portable) — `SQLGetData` prepared but not
  executed is `SQL_ERROR`/`HY010`: the statement is not in an executed state
  (not 24000; there is no cursor at all).
- `close_cursor_after_prepare` (flex / portable) — `SQLCloseCursor` in the
  prepared state is `SQL_ERROR`/`24000`: prepare opens no cursor.
- `free_stmt_close_after_prepare` (flex / portable) — `SQLFreeStmt(SQL_CLOSE)`
  after prepare succeeds and has no effect. A following `SQLExecute` stays
  pending on the SQLExecute PR, so the scenario asserts only the close.

## Expected outcomes

From `test-data/expected/function-baselines.json`. Only the scenario's own
assert steps are asserted; setup steps are skipped by the matcher
(`role: "setup"`).

New scenarios:

| Scenario | Step | Call | Return | SQLSTATE | Match |
|---|---|---|---|---|---|
| `prepare_after_exec_direct` | `exec_direct` | `SQLExecDirect(stmt, select customers)` | `SQL_SUCCESS` | — | return |
| `prepare_after_exec_direct` | `prepare` | `SQLPrepare(stmt, select customer ids)` | `SQL_ERROR` | `24000` | return, sql_state |
| `prepare_twice` | `prepare` | `SQLPrepare(stmt, select customer ids)` | `SQL_SUCCESS` | — | return |
| `prepare_twice` | `prepare_2` | `SQLPrepare(stmt, select customers)` | `SQL_SUCCESS` | — | return, sql_state |
| `prepare_after_open_cursor` | `prepare` | `SQLPrepare(stmt, select customers)` | `SQL_SUCCESS` | — | return |
| `prepare_after_open_cursor` | `execute` | `SQLExecute(stmt)` | `SQL_SUCCESS` | — | return, sql_state |
| `prepare_after_open_cursor` | `fetch` | `SQLFetch(stmt)` | `SQL_SUCCESS` | — | return |
| `prepare_after_open_cursor` | `prepare_2` | `SQLPrepare(stmt, select customer ids)` | `SQL_ERROR` | `24000` | return, sql_state |
| `prepare_after_open_cursor_no_fetch` | `prepare` | `SQLPrepare(stmt, select customers)` | `SQL_SUCCESS` | — | return |
| `prepare_after_open_cursor_no_fetch` | `execute` | `SQLExecute(stmt)` | `SQL_SUCCESS` | — | return, sql_state |
| `prepare_after_open_cursor_no_fetch` | `prepare_2` | `SQLPrepare(stmt, select customer ids)` | `SQL_ERROR` | `24000` | return, sql_state |
| `prepare_after_close_cursor` | `exec_direct` | `SQLExecDirect(stmt, select customers)` | `SQL_SUCCESS` | — | return |
| `prepare_after_close_cursor` | `close_cursor` | `SQLCloseCursor(stmt)` | `SQL_SUCCESS` | — | return, sql_state |
| `prepare_after_close_cursor` | `prepare` | `SQLPrepare(stmt, select customer ids)` | `SQL_SUCCESS` | — | return, sql_state |
| `prepare_explicit_length` | `prepare` | `SQLPrepare(stmt, "SELECT 1 -- ignored", TextLength = 8)` | `SQL_SUCCESS` | — | return |
| `prepare_negative_length` | `prepare` | `SQLPrepare(stmt, "SELECT 1", TextLength = -5)` | `SQL_ERROR` | `HY090` | return, sql_state |
| `prepare_null_handle` | `prepare` | `SQLPrepare(NULL, "select 1")` | `SQL_INVALID_HANDLE` | — | return |
| `num_result_cols_after_prepare` | `prepare` | `SQLPrepare(stmt, select customers)` | `SQL_SUCCESS` | — | return |
| `num_result_cols_after_prepare` | `num_result_cols` | `SQLNumResultCols(stmt)` | `SQL_SUCCESS` | — | return, result (`columnCount` 2) |
| `num_result_cols_after_prepare_non_query` | `prepare` | `SQLPrepare(stmt, "set nocount on")` | `SQL_SUCCESS` | — | return |
| `num_result_cols_after_prepare_non_query` | `num_result_cols` | `SQLNumResultCols(stmt)` | `SQL_SUCCESS` | — | return, result (`columnCount` 0) |
| `describe_col_after_prepare` | `prepare` | `SQLPrepare(stmt, select customers)` | `SQL_SUCCESS` | — | return |
| `describe_col_after_prepare` | `describe_col` | `SQLDescribeCol(stmt, 2)` | `SQL_SUCCESS` | — | return, result |
| `col_attribute_after_prepare` | `prepare` | `SQLPrepare(stmt, select customers)` | `SQL_SUCCESS` | — | return |
| `col_attribute_after_prepare` | `col_attribute` | `SQLColAttribute(stmt, 1, SQL_DESC_CONCISE_TYPE)` | `SQL_SUCCESS` | — | return, result (4) |
| `col_attribute_after_prepare` | `col_attribute_2` | `SQLColAttribute(stmt, 2, SQL_DESC_NAME)` | `SQL_SUCCESS` | — | return, result (`"name"`) |
| `col_attribute_after_prepare` | `col_attribute_3` | `SQLColAttribute(stmt, 1, SQL_DESC_COUNT)` | `SQL_SUCCESS` | — | return, result (2) |
| `row_count_after_prepare` | `prepare` | `SQLPrepare(stmt, select customers)` | `SQL_SUCCESS` | — | return |
| `row_count_after_prepare` | `row_count` | `SQLRowCount(stmt)` | `SQL_ERROR` | `HY010` | return, sql_state |
| `get_data_after_prepare` | `prepare` | `SQLPrepare(stmt, select customers)` | `SQL_SUCCESS` | — | return |
| `get_data_after_prepare` | `get_data` | `SQLGetData(stmt, 1, SQL_C_CHAR, 64)` | `SQL_ERROR` | `HY010` | return, sql_state |
| `close_cursor_after_prepare` | `prepare` | `SQLPrepare(stmt, select customers)` | `SQL_SUCCESS` | — | return |
| `close_cursor_after_prepare` | `close_cursor` | `SQLCloseCursor(stmt)` | `SQL_ERROR` | `24000` | return, sql_state |
| `free_stmt_close_after_prepare` | `prepare` | `SQLPrepare(stmt, select customers)` | `SQL_SUCCESS` | — | return |
| `free_stmt_close_after_prepare` | `free_stmt_SQL_CLOSE` | `SQLFreeStmt(stmt, SQL_CLOSE)` | `SQL_SUCCESS` | — | return |

Captured detail for the new scenarios:

- `prepare_after_exec_direct`, `prepare_after_open_cursor`, and
  `prepare_after_open_cursor_no_fetch` all capture `24000`. The after-fetch case
  is screened by the Driver Manager (`[Microsoft][ODBC Driver Manager] Invalid
  cursor state`); the two unfetched cases return the SQL Server driver's
  `[Microsoft][ODBC SQL Server Driver]Invalid cursor state`. The
  `CaptureDiagnostics` origin heuristic labels all three `origin: "driver"`
  because it infers origin from the SQLSTATE/message.
- `prepare_negative_length` and the `prepare_null_handle`/`invalid_handle_prepare`
  paths are Driver-Manager-screened; `prepare_null_string` records `HY009` with
  the Driver Manager's `Invalid argument value` message.
- `prepare_explicit_length` records
  `{handle: "stmt", sql: "SELECT 1 -- ignored", textLength: 8, preparedText:
  "SELECT 1"}`. The trailing comment is inert, so the captured success does not
  by itself prove the length was honored; the host-only/conformance assertion
  must check the sidecar received only the prefix.
- `get_data_after_prepare` records `{indicator: 0, text: ""}` because the
  capture tool reads its buffer even on an error; the step matches only
  `return`/`sql_state`, so the undefined buffer is not pinned.
- The `describe_col_after_prepare` result is
  `{name: "name", dataType: "SQL_WVARCHAR", dataTypeCode: -9, columnSize: 64,
  decimalDigits: 0, nullable: 0}`, matching the executed-state
  `describe_col_name` capture.
- `col_attribute_after_prepare` results are
  `{value: 4}` for `SQL_DESC_CONCISE_TYPE`, `{text: "name", stringLength: 4}`
  for `SQL_DESC_NAME`, and `{value: 2}` for `SQL_DESC_COUNT`, matching the
  executed-state captures.

Existing scenarios (unchanged captures):

| Scenario | Step | Call | Return | SQLSTATE | Match |
|---|---|---|---|---|---|
| `invalid_handle_prepare` | `prepare` | `SQLPrepare(NULL, "select 1")` | `SQL_INVALID_HANDLE` | — | return |
| `prepare_on_disconnected_connection` | `prepare` | `SQLPrepare(stmt, ...)` after disconnect | `SQL_INVALID_HANDLE` | — | return |
| `prepare_execute_valid_select` | `prepare` / `execute` | `SQLPrepare`, `SQLExecute` | `SQL_SUCCESS` / `SQL_SUCCESS` | — | return |
| `prepare_empty_string` | `prepare` | `SQLPrepare(stmt, "")` | `SQL_SUCCESS` | — | return, sql_state |
| `prepare_null_string` | `prepare` | `SQLPrepare(stmt, NULL)` | `SQL_ERROR` | `HY009` | return, sql_state |
| `prepare_invalid_sql` | `prepare` | `SQLPrepare(stmt, select missing_table)` | `SQL_SUCCESS` | — | return |
| `execute_prepared_invalid_sql` | `execute` | `SQLExecute(stmt)` | `SQL_ERROR` | `42S02` | return, sql_state |
| `execute_before_prepare` | `execute` | `SQLExecute(stmt)` | `SQL_ERROR` | `HY010` | return, sql_state |
| `execute_after_exec_direct` | `execute` | `SQLExecute(stmt)` | `SQL_ERROR` | `HY010` | return, sql_state |
| `double_execute_after_prepare` | `execute_2` | second `SQLExecute(stmt)` | `SQL_ERROR` | `24000` | return, sql_state |
| `exec_direct_after_prepare` | `prepare` / `exec_direct` | `SQLPrepare`, `SQLExecDirect` | `SQL_SUCCESS` / `SQL_SUCCESS` | — | return |
| `fetch_before_execute` | `fetch` | `SQLFetch(stmt)` after prepare | `SQL_ERROR` | `HY010` | return |
| `disconnect_with_live_statement` | `execute` | `SQLExecute(stmt)` after disconnect | `SQL_INVALID_HANDLE` | — | return, sql_state |

The setup `connect` step in every scenario returns `SQL_SUCCESS_WITH_INFO` with
the SQL Server `01000` informational records; it is `role: "setup"` and matched
only on `return`. No SQL Server message text or native error is asserted.

## Replay plan

- `DriverApi` methods needed:
  - `prepare(stmt, text: Option<&mut [u8]>, length: SQLINTEGER)` — the new
    mapping for capture call `SQLPrepare`, added to `SUPPORTED_CALLS` in
    `test-harness/src/function_baseline_replay.rs`. The text pointer is null
    when the step's `sql` is null; the length is `SQL_NTS` unless the step
    records a `textLength`, which must be used exactly (including a negative
    value). The `preparedText` arg documents the prefix; the runner should pass
    the full recorded `sql` buffer with the recorded length, as `exec_direct`
    does.
  - `execute` — **not added in this PR.** `SQLExecute` stays outside
    `SUPPORTED_CALLS`, so every scenario containing it remains pending.
  - Existing mappings used by the prepared-state steps: `alloc_handle`,
    `set_env_attr`, `driver_connect`, `disconnect`, `exec_direct`, `free_stmt`,
    `close_cursor`, `fetch`, `num_result_cols`, `describe_col`,
    `col_attribute_*`, `row_count`, `get_data_bytes`, `get_diag_rec`.
- Replay test location: `test-harness/tests/function_baseline_replay.rs`
  (`function_baselines_replay_against_the_mock`), driven through the harness
  replay runner. Classification and the golden set live in
  `test-harness/src/function_baseline_replay.rs`.
- Assertions: `step_matches` (only the fields in each step's `match` list;
  setup steps skipped).
- `PENDING_REPLAY` entries this spec adds or removes: **none**. All new
  flex/portable scenarios are auto-pending because the replay runner has no
  `SQLPrepare` mapping. The four existing entries
  (`set_env_attr_invalid_attribute`, `connect_empty_connection_string`,
  `diag_rec_iteration`, `get_data_null_repeated`) stay.
- Mock sidecar dependency: `test-harness/src/bin/mock_sidecar.rs` currently
  answers `Prepare` with `HY010`/"not implemented". The SQLPrepare PR must make
  the mock store the query keyed by `(connection_id, statement_id)` and return
  the catalog's result metadata (the same metadata `ExecDirect` returns) so the
  prepared-state metadata scenarios replay. This is coder work, not a fixture
  change.

Per-scenario outcome for this fixture commit (mock replay):

| Scenario | Classification | Outcome |
|---|---|---|
| `prepare_after_exec_direct` | flex / dm | not replayed (24000 cursor state, reference-only). |
| `prepare_twice` | flex / portable | auto-pending: `SQLPrepare` has no replay mapping. |
| `prepare_after_open_cursor` | flex / dm | not replayed (24000 cursor state; also contains `SQLExecute`). |
| `prepare_after_open_cursor_no_fetch` | flex / dm | not replayed (24000 cursor state; also contains `SQLExecute`). |
| `prepare_after_close_cursor` | flex / portable | auto-pending: `SQLPrepare` has no replay mapping. |
| `prepare_explicit_length` | flex / portable | auto-pending: `SQLPrepare` has no replay mapping. |
| `prepare_negative_length` | flex / dm | not replayed (DM screens `HY090`). |
| `prepare_null_handle` | flex / dm | not replayed (DM screens the null handle). |
| `num_result_cols_after_prepare` | flex / portable | auto-pending: `SQLPrepare` has no replay mapping. |
| `num_result_cols_after_prepare_non_query` | flex / portable | auto-pending: `SQLPrepare` has no replay mapping. |
| `describe_col_after_prepare` | flex / portable | auto-pending: `SQLPrepare` has no replay mapping. |
| `col_attribute_after_prepare` | flex / portable | auto-pending: `SQLPrepare` has no replay mapping. |
| `row_count_after_prepare` | flex / portable | auto-pending: `SQLPrepare` has no replay mapping. |
| `get_data_after_prepare` | flex / portable | auto-pending: `SQLPrepare` has no replay mapping. |
| `close_cursor_after_prepare` | flex / portable | auto-pending: `SQLPrepare` has no replay mapping. |
| `free_stmt_close_after_prepare` | flex / portable | auto-pending: `SQLPrepare` has no replay mapping. |

Fixture-commit totals against the mock: **138 passed, 25 pending, 0 failed**
(163 flex/portable scenarios are policy-admitted; 4 are in `PENDING_REPLAY`, and
the rest are pending on an unmapped call). The golden
`replayable_scenarios_are_the_expected_set` list is unchanged because every new
scenario is either not policy-admitted or pending.

### Two-PR replay plan

**PR 1 — SQLPrepare (this PR's coder commit).** Add the `SQLPrepare` replay
mapping and `SUPPORTED_CALLS` entry; teach the mock sidecar to prepare and
return metadata. These prepared-only scenarios then join the golden set
(16 names, listed roughly in catalog order):

- Existing: `prepare_on_disconnected_connection`, `prepare_empty_string`,
  `prepare_null_string`, `fetch_before_execute`, `exec_direct_after_prepare`.
- New: `prepare_twice`, `prepare_after_close_cursor`, `prepare_explicit_length`,
  `num_result_cols_after_prepare`, `num_result_cols_after_prepare_non_query`,
  `describe_col_after_prepare`, `col_attribute_after_prepare`,
  `row_count_after_prepare`, `get_data_after_prepare`,
  `close_cursor_after_prepare`, `free_stmt_close_after_prepare`.

Expected mock result after PR 1: **154 passed, 9 pending, 0 failed** (the 25
pending drop by exactly these 16). The coder updates
`replayable_scenarios_are_the_expected_set` deliberately and leaves
`PENDING_REPLAY` unchanged. If any of the 16 is red against the mock, it needs a
`PENDING_REPLAY` entry with the deviation reason and a `docs/deferred.md` item;
do not delete a `match` field to make it pass.

The prepared-state metadata scenarios are the contract for the core host change:
the host installs the IRD from the `prepare` reply. `row_count_after_prepare`
(`HY010`), `get_data_after_prepare` (`HY010`), and
`close_cursor_after_prepare` (`24000`) pin that no execute has happened:
`SQLRowCount` has no executed count, `SQLGetData` is not in an executed state,
and prepare opened no cursor.

After PR 1 the coder should add a host-only/conformance test for
`prepare_explicit_length` that asserts the sidecar receives the
`preparedText` prefix with `TextLength` 8 (the replay asserts only the return,
because the trailing comment is inert). The coder also writes the reference-only
host tests for the DM-screened paths (`prepare_negative_length`,
`prepare_null_handle`, and the 24000 cursor-state paths), since those scenarios
never replay.

**PR 2 — SQLExecute (separate).** Add the `SQLExecute` mapping and
`SUPPORTED_CALLS` entry; these scenarios then leave the pending set and join the
golden set: `prepare_execute_valid_select`, `execute_before_prepare`,
`execute_after_exec_direct`, `double_execute_after_prepare`,
`disconnect_with_live_statement`. `execute_prepared_invalid_sql` is
capture-only/server and never replays. The flex/dm cursor scenarios
(`prepare_after_open_cursor`, `prepare_after_open_cursor_no_fetch`) remain
reference-only and never replay.

## Conflicts / pending

- **`prepare_after_exec_direct` does not show replacement.** The plan expected
  the prepare to replace the direct statement. The capture returns
  `SQL_ERROR`/`24000` because the direct SELECT opened an unfetched cursor; this
  agrees with the [SQLPrepare reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlprepare-function?view=sql-server-ver17)
  24000 "cursor open, `SQLFetch` not called" rule. The scenario is kept as
  captured, reclassified flex/dm per the 24000 policy, and does not pin
  replacement. The replacement path is observed by
  `prepare_after_close_cursor` (execute, close, then prepare succeeds).
- **Server-side prepare validation is deferred.** `prepare_invalid_sql`
  succeeds and `execute_prepared_invalid_sql` fails with `42S02` at
  `SQLExecute`, matching the reference's warning that some drivers cannot
  return syntax/access errors at prepare. The SQLPrepare slice must store the
  query without fabricating a prepare-time error; the SQLExecute PR surfaces the
  deferred error. Recorded as a `docs/deferred.md` item.
- **Parameter markers are out of scope.** No scenario uses `?`; there is no
  `SQLBindParameter` and the sidecars have no parameterized queries. Recorded as
  a `docs/deferred.md` item.
- **24000 cursor-state classification.** The after-fetch `24000` is produced by
  the Driver Manager; the two unfetched `24000` cases return the SQL Server
  driver's diagnostic. Per the architect's replay policy all cursor-state 24000
  paths are flex/dm (reference-only) and the host behavior is pinned by a
  host-only test.
- **Prepared-state metadata resolves three Phase 1 deferrals.**
  `num_result_cols_after_prepare`, `describe_col_after_prepare`, and
  `col_attribute_after_prepare` resolve the prepared-state items in
  `docs/deferred.md`. The executed-state captures are unchanged.
- **`SQL_NULLABLE_UNKNOWN` remains unrepresentable.** The wire
  `Column.nullable` is a `bool`; `describe_col_after_prepare` (like the executed
  captures) sees 0/1 only. The existing deferral stands.
- **Null-handle duplication.** `prepare_null_handle` and the pre-existing
  `invalid_handle_prepare` assert the same DM behavior; the new scenario exists
  to record the handle as `"null"` and is flex/dm either way. No capture was
  re-authored.
- **No timeout/cancel test.** Statement requests serialize on the environment
  transport; per-request deadlines and cancellation remain deferred to #1
  (ADR 0002). Asynchronous execution is out of scope.
