# SQLFreeStmt (Phase 0)

This spec covers `SQLFreeStmt` for all four options (`SQL_CLOSE`, `SQL_DROP`,
`SQL_UNBIND`, `SQL_RESET_PARAMS`), the unknown-option error, and the invalid,
stale, and disconnected handle states. The behavior is captured from `odbc32.dll`
(the Windows Driver Manager) against the SQL Server driver; the fixture is the
Phase 0a capture batch plus four scenarios added by this fixture commit for
documented paths the batch did not cover (cursor close observed by a later
fetch, invalid handle, use after free, and use after disconnect). No flex-odbc
implementation exists yet; every outcome below is the captured SQL Server /
Driver Manager behavior.

Phase 0a had already captured `free_stmt_close_with_open_cursor`,
`free_stmt_close_without_cursor`, `free_stmt_drop_then_use`,
`free_stmt_unbind`, `free_stmt_reset_params`, `free_stmt_invalid_option`,
`free_handle_stmt_double_free`, and `disconnect_with_live_statement`; those were
not re-authored. The four new scenarios are appended to the end of the
`Statement` domain list so the catalog order stays insertion-only.

## Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlfreestmt-function?view=sql-server-ver17
- Related: [SQLFreeHandle](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlfreehandle-function?view=sql-server-ver17),
  [SQLCloseCursor](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlclosecursor-function?view=sql-server-ver17),
  [SQLFetch](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlfetch-function?view=sql-server-ver17)

Signature:

```c
SQLRETURN SQLFreeStmt(SQLHSTMT StatementHandle, SQLUSMALLINT Option);
```

The reference defines the options as:

- `SQL_CLOSE` — closes the cursor associated with `StatementHandle` (if one was
  defined) and discards all pending results. If no cursor is open the option has
  no effect for the application (unlike `SQLCloseCursor`, which returns `24000`).
  The application can reopen the cursor by executing a `SELECT` again.
- `SQL_DROP` — deprecated; the Driver Manager maps the call to
  `SQLFreeHandle(SQL_HANDLE_STMT, StatementHandle)`.
- `SQL_UNBIND` — sets the ARD `SQL_DESC_COUNT` to 0, releasing column buffers
  bound by `SQLBindCol`. The bookmark column is not unbound; the bookmark record
  and its binding survive.
- `SQL_RESET_PARAMS` — sets the APD `SQL_DESC_COUNT` to 0, releasing parameter
  buffers set by `SQLBindParameter`.

Returns `SQL_SUCCESS`, `SQL_SUCCESS_WITH_INFO`, `SQL_ERROR`, or
`SQL_INVALID_HANDLE`. The reference SQLSTATE table lists `01000` (success with
info), `HY000`, `HY001`, `HY010` (function sequence, all (DM) cases involving
async/data-at-execution), `HY013`, `HY092` (option type out of range, (DM)),
`HYT01`, and `IM001`. The reference also states that the Driver Manager does not
check the validity of a handle in a function call and that an application must
not use a statement handle after freeing it.

Only `HY092` and `SQL_INVALID_HANDLE` are reachable and captured in this slice;
the host has no async, data-at-execution, or unsupported-function path, so
`01000`/`HY000`/`HY001`/`HY010`/`HY013`/`HYT01`/`IM001` are not asserted here.

## Handle and cursor behavior

The host must implement this entrypoint itself even for `SQL_DROP`, because
direct-FFI callers (the ABI tests and the harness) call the DLL without the
Driver Manager; the DM mapping described in the reference does not exist for
them. Per D10:

- `SQL_CLOSE`, `SQL_UNBIND`, and `SQL_RESET_PARAMS` return `SQL_SUCCESS`;
- an unknown option returns `SQL_ERROR`/`HY092`;
- `SQL_DROP` releases the sidecar statement (best-effort `free_stmt`) and then
  frees the local handle, so every later call on it returns
  `SQL_INVALID_HANDLE`.

`SQL_CLOSE` must also discard the statement's buffered cursor state: the host's
`SQLFetch` already returns `HY010` when no cursor is open, and
`free_stmt_close_then_fetch` requires that state after `SQL_CLOSE`. The host's
`SQLDisconnect` invalidates live statement handles (D1); `SQLFreeStmt` on such a
handle is `SQL_INVALID_HANDLE` like any other statement call
(`free_stmt_after_disconnect`).

Because `SQLBindCol` and `SQLBindParameter` are not implemented, no column or
parameter buffers exist to release: `SQL_UNBIND` and `SQL_RESET_PARAMS` can only
prove that the options are accepted. `SQLBindCol`/`SQLBindParameter` coverage
belongs to those entrypoints when they land. The reference's bookmark rule for
`SQL_UNBIND` (the bookmark column is not unbound) is host-local ARD state; see
the host-local test note below.

## Scenarios

All scenarios are Phase 0. `replay`/`portability` are the authored
classification; see the replay plan for what each one does.

Existing (Phase 0a), reused by this spec:

- `free_stmt_close_with_open_cursor` (flex / portable) — execute a select, fetch
  one row, then `SQLFreeStmt(SQL_CLOSE)`; proves the option succeeds with an
  open cursor and pending results.
- `free_stmt_close_without_cursor` (flex / portable) — `SQLFreeStmt(SQL_CLOSE)`
  with no cursor open; proves the reference's "no effect" success path rather
  than the `SQLCloseCursor` `24000`.
- `free_stmt_drop_then_use` (flex / dm) — `SQLFreeStmt(SQL_DROP)` succeeds and a
  later `SQLExecute` is `SQL_INVALID_HANDLE`; proves the handle is gone after
  `SQL_DROP`. Reference-only because the DM maps `SQL_DROP` to `SQLFreeHandle`.
- `free_stmt_unbind` (flex / portable) — execute a select, then
  `SQLFreeStmt(SQL_UNBIND)`; proves the option is accepted.
- `free_stmt_reset_params` (flex / portable) — `SQLFreeStmt(SQL_RESET_PARAMS)`
  with no parameters bound; proves the option is accepted.
- `free_stmt_invalid_option` (flex / portable) — option `99` returns
  `SQL_ERROR`/`HY092`.
- `free_handle_stmt_double_free` (flex / dm) — `SQLFreeHandle(STMT)` then a
  second free is `SQL_INVALID_HANDLE`; SQLFreeHandle context, never replayed.
- `disconnect_with_live_statement` (flex / portable) — prepare, disconnect,
  then `SQLExecute` is `SQL_INVALID_HANDLE`; the D1 evidence used to classify
  the new after-disconnect scenario.

Added by this fixture commit (appended after `exec_direct_after_prepare`):

- `free_stmt_close_then_fetch` (flex / portable) — execute a select, fetch one
  row, `SQLFreeStmt(SQL_CLOSE)`, then `SQLFetch`; proves `SQL_CLOSE` actually
  closes the cursor and discards pending results (the second fetch is
  `SQL_ERROR`/`HY010`, not `SQL_SUCCESS`).
- `free_stmt_invalid_handle` (flex / dm) — `SQLFreeStmt(NULL, SQL_CLOSE)`
  returns `SQL_INVALID_HANDLE`; reference-only invalid-handle path.
- `free_stmt_after_free` (flex / dm) — free the statement with
  `SQLFreeHandle(STMT)`, then call `SQLFreeStmt(stmt, SQL_CLOSE)` on the stale
  handle; returns `SQL_INVALID_HANDLE`. Reference-only use-after-free path.
- `free_stmt_after_disconnect` (flex / portable) — allocate and connect, then
  `SQLDisconnect` and `SQLFreeStmt(stmt, SQL_CLOSE)`; D1 invalidation makes the
  free `SQL_INVALID_HANDLE`.

The capture helper `ScenarioContext.FreeStmt` now records the actual handle name
(`"stmt"`/`"null"`) instead of hard-coding `"stmt"`. This changes no existing
capture: every Phase 0a scenario passes the live statement, whose name is
`"stmt"`, and the checked-in JSON for those scenarios is byte-identical.

## Expected outcomes

From `test-data/expected/function-baselines.json`. Only a scenario's own
`role: "assert"` steps are matched; setup steps are skipped by the matcher. The
setup `connect` step in every scenario returns `SQL_SUCCESS_WITH_INFO` with the
SQL Server `01000` informational records (changed database/language) and is
matched only on `return`.

| Scenario | Step id | Call | Return | SQLSTATE | Match |
|---|---|---|---|---|---|
| `free_stmt_close_with_open_cursor` | `exec_direct` | `SQLExecDirect(stmt, "select customer_id from customers order by customer_id")` | `SQL_SUCCESS` | — | return |
| `free_stmt_close_with_open_cursor` | `fetch` | `SQLFetch(stmt)` | `SQL_SUCCESS` | — | return |
| `free_stmt_close_with_open_cursor` | `free_stmt_SQL_CLOSE` | `SQLFreeStmt(stmt, SQL_CLOSE)` | `SQL_SUCCESS` | — | return |
| `free_stmt_close_without_cursor` | `free_stmt_SQL_CLOSE` | `SQLFreeStmt(stmt, SQL_CLOSE)` | `SQL_SUCCESS` | — | return |
| `free_stmt_close_then_fetch` | `exec_direct` | `SQLExecDirect(stmt, "select customer_id from customers order by customer_id")` | `SQL_SUCCESS` | — | return |
| `free_stmt_close_then_fetch` | `fetch` | `SQLFetch(stmt)` | `SQL_SUCCESS` | — | return |
| `free_stmt_close_then_fetch` | `free_stmt_SQL_CLOSE` | `SQLFreeStmt(stmt, SQL_CLOSE)` | `SQL_SUCCESS` | — | return |
| `free_stmt_close_then_fetch` | `fetch_2` | `SQLFetch(stmt)` after the close | `SQL_ERROR` | `HY010` | return |
| `free_stmt_drop_then_use` | `free_stmt_SQL_DROP` | `SQLFreeStmt(stmt, SQL_DROP)` | `SQL_SUCCESS` | — | return |
| `free_stmt_drop_then_use` | `execute` | `SQLExecute(stmt)` after the drop | `SQL_INVALID_HANDLE` | — (null) | return, sql_state |
| `free_stmt_unbind` | `exec_direct` | `SQLExecDirect(stmt, "select customer_id from customers order by customer_id")` | `SQL_SUCCESS` | — | return |
| `free_stmt_unbind` | `free_stmt_SQL_UNBIND` | `SQLFreeStmt(stmt, SQL_UNBIND)` | `SQL_SUCCESS` | — | return |
| `free_stmt_reset_params` | `free_stmt_SQL_RESET_PARAMS` | `SQLFreeStmt(stmt, SQL_RESET_PARAMS)` | `SQL_SUCCESS` | — | return |
| `free_stmt_invalid_option` | `free_stmt_option(99)` | `SQLFreeStmt(stmt, 99)` | `SQL_ERROR` | `HY092` | return, sql_state |
| `free_stmt_invalid_handle` | `free_stmt_SQL_CLOSE` | `SQLFreeStmt(NULL, SQL_CLOSE)` | `SQL_INVALID_HANDLE` | — | return |
| `free_stmt_after_free` | `free_stmt_stmt` | `SQLFreeHandle(SQL_HANDLE_STMT, stmt)` | `SQL_SUCCESS` | — | return |
| `free_stmt_after_free` | `free_stmt_SQL_CLOSE` | `SQLFreeStmt(stmt, SQL_CLOSE)` after the free | `SQL_INVALID_HANDLE` | — | return |
| `free_stmt_after_disconnect` | `disconnect` | `SQLDisconnect(dbc)` | `SQL_SUCCESS` | — | return, sql_state |
| `free_stmt_after_disconnect` | `free_stmt_SQL_CLOSE` | `SQLFreeStmt(stmt, SQL_CLOSE)` after the disconnect | `SQL_INVALID_HANDLE` | — | return, sql_state |
| `free_handle_stmt_double_free` | `free_stmt_stmt` | `SQLFreeHandle(SQL_HANDLE_STMT, stmt)` | `SQL_SUCCESS` | — | return |
| `free_handle_stmt_double_free` | `free_stmt_stmt_2` | second `SQLFreeHandle(SQL_HANDLE_STMT, stmt)` | `SQL_INVALID_HANDLE` | — | return |
| `disconnect_with_live_statement` | `prepare` | `SQLPrepare(stmt, "select customer_id from customers order by customer_id")` | `SQL_SUCCESS` | — | return |
| `disconnect_with_live_statement` | `disconnect` | `SQLDisconnect(dbc)` | `SQL_SUCCESS` | — | return, sql_state |
| `disconnect_with_live_statement` | `execute` | `SQLExecute(stmt)` after the disconnect | `SQL_INVALID_HANDLE` | — | return, sql_state |

Captured (unmatched) detail:

- `free_stmt_close_then_fetch` / `fetch_2` records `HY010` with the message
  `[Microsoft][ODBC Driver Manager] Function sequence error`; the step matches
  only `return` (the `SQLFetch` capture call does not take a match policy), so
  the replay asserts `SQL_ERROR`. The SQLSTATE is the reference's `HY010` and is
  recorded for the record only.
- `free_stmt_invalid_option` records the DM message
  `[Microsoft][ODBC Driver Manager] Option type out of range`; only `return` and
  `sql_state` are matched, never the message.
- `free_stmt_invalid_handle` and `free_stmt_after_free` record no diagnostics and
  no SQLSTATE (`SQL_INVALID_HANDLE` carries none in the capture).
- `free_stmt_after_disconnect` records `SQL_INVALID_HANDLE` with a null
  SQLSTATE; `sql_state` is matched, so the host must also produce no diagnostic
  state for the invalid handle (the replay's `get_diag_rec` returns none).

## Replay plan

- `DriverApi` methods needed: `free_stmt(stmt, option)`. The replay runner has a
  `KNOWN_CALLS` entry for `SQLFreeStmt` but no `SUPPORTED_CALLS` mapping, so
  every flex/portable scenario below is auto-pending until the coder adds the
  mapping to `test-harness/src/function_baseline_replay.rs`.
- Option argument decoding for the runner: `SQL_CLOSE`, `SQL_DROP`,
  `SQL_UNBIND`, `SQL_RESET_PARAMS`, and the literal `option(99)` (the capture
  records the unknown option by name, not as a number). The handle argument is
  `"stmt"` or `"null"`; `ReplayState::handle` already maps both.
- Replay test location and scenario filter: the golden replay in
  `test-harness/tests/function_baseline_replay.rs`
  (`function_baselines_replay_against_the_mock`) drives
  `function_baseline_replay::replay_document` against the mock sidecar; the
  harness CLI runs the same set with `--replay`, or a focused conformance test
  can call `replay_scenario` for one scenario.
- `PENDING_REPLAY` entries this spec adds: **none**. The pending flex/portable
  scenarios are pending on an unmapped call (`SQLFreeStmt`, or
  `SQLPrepare`/`SQLExecute` for `disconnect_with_live_statement`), which
  `classify_scenario` already reports; no explicit entry is needed until a
  mapping exists and behaves differently from the capture.
- Assertions: `step_matches` over the steps above; setup steps are skipped.
- Golden set: unchanged by this fixture commit (still the 27 names pinned in
  `replayable_scenarios_are_the_expected_set`). Fixture-commit totals against
  the mock: **27 passed, 29 pending, 0 failed** over 68 catalog scenarios (12
  flex/dm or capture-only scenarios are excluded by policy).

Per-scenario outcome:

| Scenario | Classification | Outcome |
|---|---|---|
| `free_stmt_close_with_open_cursor` | flex / portable | auto-pending on `SQLFreeStmt`; green once mapped if `SQL_CLOSE` succeeds. |
| `free_stmt_close_without_cursor` | flex / portable | auto-pending on `SQLFreeStmt`; green once mapped if the no-cursor case succeeds. |
| `free_stmt_close_then_fetch` | flex / portable | auto-pending on `SQLFreeStmt`; green once mapped if the host closes its buffered cursor so the next `SQLFetch` is `HY010`. |
| `free_stmt_drop_then_use` | flex / dm | never replayed: the DM maps `SQL_DROP` to `SQLFreeHandle`; the capture is reference-only. |
| `free_stmt_unbind` | flex / portable | auto-pending on `SQLFreeStmt`; green once mapped if `SQL_UNBIND` succeeds. |
| `free_stmt_reset_params` | flex / portable | auto-pending on `SQLFreeStmt`; green once mapped if `SQL_RESET_PARAMS` succeeds. |
| `free_stmt_invalid_option` | flex / portable | auto-pending on `SQLFreeStmt`; green once mapped if option `99` is `HY092`. |
| `free_stmt_invalid_handle` | flex / dm | never replayed: invalid/Driver-Manager-screened handle, reference-only. |
| `free_stmt_after_free` | flex / dm | never replayed: use after free, reference-only. |
| `free_stmt_after_disconnect` | flex / portable | auto-pending on `SQLFreeStmt`; green once mapped if D1 invalidation makes the free `SQL_INVALID_HANDLE`. |
| `free_handle_stmt_double_free` | flex / dm | never replayed: DM screens the stale handle; SQLFreeHandle context, not this slice. |
| `disconnect_with_live_statement` | flex / portable | auto-pending on `SQLPrepare`/`SQLExecute`, not on `SQLFreeStmt`; D1 evidence only. |

When the coder adds the `free_stmt` mapping and the host matches the capture,
these seven scenarios replay green and join the golden pin (27 -> 34):
`free_stmt_close_with_open_cursor`, `free_stmt_close_without_cursor`,
`free_stmt_close_then_fetch`, `free_stmt_unbind`, `free_stmt_reset_params`,
`free_stmt_invalid_option`, `free_stmt_after_disconnect`. If any one deviates,
do not delete a matched field: add it to `PENDING_REPLAY` with the deviation
reason and record it in `docs/archive/deferred.md`.

### `SQL_DROP` sidecar release

`free_stmt_drop_then_use` is flex/dm, so the replay policy never exercises the
host's `SQL_DROP` path. The captured step proves only that `SQL_DROP` succeeds
and the handle is unusable afterwards. Per D10 the host must also send the
best-effort sidecar `free_stmt` before freeing the local handle. That is not
observable in a SQL Server capture; the coder must assert it in a host-only
conformance test through the mock sidecar's report file (the same mechanism as
`test-harness/tests/statement_free.rs`): `SQLFreeStmt(stmt, SQL_DROP)` returns
`SQL_SUCCESS`, the report contains `free_stmt <connection_id> <statement_id>`
with non-zero ids, and a subsequent statement call on the same handle returns
`SQL_INVALID_HANDLE`. `SQLFreeHandle` on the dropped handle must not free it a
second time (or must return `SQL_INVALID_HANDLE`).

### `SQL_UNBIND` bookmark survival

`free_stmt_unbind` proves only that the option is accepted; the reference's
bookmark rule is host-local ARD state and has no capture. The unit test
`descriptor.rs::clear_bindings_keeps_the_bookmark_record_and_its_binding` and
the SDK test `free_stmt_unbind_keeps_the_bookmark_binding_through_the_dll` in
`sdk/abi-tests/tests/statement_descriptor.rs` pin that
`SQLFreeStmt(SQL_UNBIND)` clears the ordinary column bindings and resets
`SQL_DESC_COUNT` to 0 while keeping the ARD bookmark record and its
`SQL_DESC_DATA_PTR`/`SQL_DESC_INDICATOR_PTR`/`SQL_DESC_OCTET_LENGTH_PTR`
binding (and the fetch binding).

## Conflicts / pending

- **No reference-vs-capture conflict.** Every captured return code and SQLSTATE
  matches the reference: `SQL_CLOSE` succeeds with and without a cursor and
  closes the cursor, `SQL_UNBIND`/`SQL_RESET_PARAMS` succeed,
  `SQL_DROP` succeeds and invalidates the handle, option `99` is `HY092`, and
  null/stale/disconnected handles are `SQL_INVALID_HANDLE`.
- **`HY092` is marked (DM) in the reference and the capture message is the
  Driver Manager's.** `free_stmt_invalid_option` is deliberately classified
  flex/portable because the host implements the option check itself for
  direct-FFI callers, exactly as it does for the (DM)-marked
  `SQLExecDirect` null-text case. No behavior change is requested; this is a
  host adoption of the reference, not a capture deviation.
- **`SQL_DROP` is DM-mapped.** The reference maps `SQL_DROP` to
  `SQLFreeHandle`, so the SQL Server capture can never observe a driver's
  `SQLFreeStmt(SQL_DROP)`; `free_stmt_drop_then_use` is `portability: "dm"` for
  that reason. The host must still implement `SQL_DROP` for direct-FFI callers
  (D10); the sidecar-release assertion lives in the host-only conformance test
  described above.
- **`SQL_UNBIND`/`SQL_RESET_PARAMS` cannot be observed beyond acceptance.**
  `SQLBindCol`/`SQLBindParameter` are unimplemented, so the capture proves only
  that the options succeed; buffer release is not observable until those
  entrypoints land and own their own scenarios. The reference's bookmark rule
  for `SQL_UNBIND` (the bookmark column is not unbound) is host-local ARD state
  covered by the host-local test described above.
- **Pending on implementation, not a deviation.** The seven flex/portable
  `free_stmt_*` scenarios stay auto-pending until the coder adds the replay
  mapping and the `SQLFreeStmt` entrypoint; no `PENDING_REPLAY` entry or
  `docs/archive/deferred.md` item is needed for them.
- **No timeout/cancel test.** `SQLFreeStmt` does not cross the transport except
  for the best-effort `SQL_DROP` free, which ignores transport errors; request
  deadlines and cancellation remain deferred to #1 (ADR 0002).
