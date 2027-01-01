# Explicit descriptor handles (Phase 1 foundation)

This spec covers the foundation for explicit descriptors: allocating a
connection-scoped descriptor with `SQLAllocHandle(SQL_HANDLE_DESC, dbc, &desc)`
and freeing it with `SQLFreeHandle(SQL_HANDLE_DESC, desc)` through the existing
exports. No new entrypoint name is added and the wire is unchanged; descriptors
are host-local ODBC state.

The slice is deliberately narrow (ADR 0003 section 5): there is no
`SQLSetDescField`/`SQLGetDescField`, `SQLSetDescRec`/`SQLGetDescRec`,
`SQLCopyDesc`, `SQLSetStmtAttr`, or `SQLGetStmtAttr`. An explicitly allocated
descriptor is allocated and freed but is never populated, bound, or inspected.
The four implicit descriptors (ARD/APD/IRD/IPD) are statement-owned objects, not
registry handles, so only explicit descriptors are reachable through
`SQL_HANDLE_DESC`. Descriptor field access and binding arrive with
`SQLBindCol`/`SQLBindParameter`.

## Reference

- SQLAllocHandle:
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlallochandle-function?view=sql-server-ver17
- SQLFreeHandle:
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlfreehandle-function?view=sql-server-ver17

The reference states:

- For `HandleType = SQL_HANDLE_DESC`, `InputHandle` "must be a connection
  handle" (`SQL_HANDLE_STMT` or `SQL_HANDLE_DESC` take a connection handle).
- `08003` (connection not open): "The connection process must be completed
  successfully (and the connection must be open) for the driver to allocate a
  statement or descriptor handle." The reference marks the row as Driver
  Manager behavior.
- `HY009` (invalid use of null pointer): `OutputHandlePtr` was null (Driver
  Manager). On error, a non-null `OutputHandlePtr` is set to `SQL_NULL_HDESC`.
- "Explicitly allocated descriptors are associated with a connection handle
  instead of a statement handle ... Descriptors remain allocated only when an
  application is actually connected to the database." They are freed
  explicitly with `SQLFreeHandle(SQL_HANDLE_DESC, ...)` or implicitly when the
  connection is closed.
- `SQLFreeHandle(SQL_HANDLE_DESC)` returns `SQL_SUCCESS`, `SQL_ERROR` (the
  handle is still valid), or `SQL_INVALID_HANDLE`. Freeing a connection with
  unreleased subsidiary handles or without `SQLDisconnect` is `HY010`
  (Driver Manager). `HY017` (automatic descriptor handle) is unreachable here
  because implicit descriptors are not exposed as handles.
- "SQLDisconnect automatically drops any statements and descriptors open on the
  connection." An application must not use a handle after it is freed, and "the
  Driver Manager does not check the validity of a handle in a function call."

## Scenarios

All scenarios are Phase 1 in the catalog. Names are appended at the end of
`Scenarios/DescriptorScenarios.cs`; `Catalog.All` concatenates the domain last,
so the checked-in scenario order is preserved.

| Scenario | Portability | What it proves |
|---|---|---|
| `alloc_desc_on_connected_connection` | flex/portable | Allocating an explicit descriptor from an open connection succeeds. |
| `alloc_desc_on_allocated_connection` | flex/portable | A connection handle that is allocated but not open yields `08003`. |
| `alloc_desc_after_disconnect` | flex/portable | After `SQLDisconnect` (the DBC is still allocated) allocation yields `08003`. |
| `alloc_desc_null_output` | flex/dm | A null `OutputHandlePtr` is rejected by the Driver Manager with `HY009`. |
| `free_desc_handle` | flex/portable | A user-allocated descriptor frees with `SQL_SUCCESS`. |
| `free_desc_handle_twice` | flex/dm | Freeing the stale descriptor handle a second time is `SQL_INVALID_HANDLE`. |
| `free_dbc_with_live_desc` | flex/portable | A connection with a live subsidiary descriptor cannot be freed: `HY010`. |
| `disconnect_with_live_desc` | flex/portable | `SQLDisconnect` succeeds while an explicit descriptor is live; the descriptor is dropped implicitly. |
| `alloc_desc_from_env_parent` | flex/dm | A valid environment handle passed as `InputHandle` is rejected: `SQL_INVALID_HANDLE`. |
| `alloc_desc_from_null_parent` | flex/dm | A null `InputHandle` is rejected: `SQL_INVALID_HANDLE`. |

Setup is `alloc_env`, `set_env_attr`
(`SQL_ATTR_ODBC_VERSION = SQL_OV_ODBC3`), and `alloc_dbc`, plus `connect` for
the open-connection scenarios (`alloc_desc_on_connected_connection`,
`alloc_desc_after_disconnect`, `alloc_desc_null_output`, `free_desc_handle`,
`free_desc_handle_twice`, `free_dbc_with_live_desc`, and
`disconnect_with_live_desc`). `alloc_desc_on_allocated_connection` stops at
`alloc_dbc`; `alloc_desc_from_env_parent` has only `alloc_env` and
`set_env_attr`; `alloc_desc_from_null_parent` has no setup because the input
handle is null. All setup steps are `role: "setup"` and are skipped by the
matcher. The connect step returns `SQL_SUCCESS_WITH_INFO` with the SQL Server
`01000` informational records; no message text is asserted.

## Expected outcomes

From `test-data/expected/function-baselines.json` (asserted steps only):

| Scenario | Step id | Call | Return | SQLSTATE | Match |
|---|---|---|---|---|---|
| `alloc_desc_on_connected_connection` | `alloc_desc` | `SQLAllocHandle(SQL_HANDLE_DESC, dbc, &desc)` | `SQL_SUCCESS` | — | return |
| `alloc_desc_on_allocated_connection` | `alloc_desc` | `SQLAllocHandle(SQL_HANDLE_DESC, dbc, &desc)` | `SQL_ERROR` | `08003` | return, sql_state |
| `alloc_desc_after_disconnect` | `disconnect` | `SQLDisconnect(dbc)` | `SQL_SUCCESS` | — | return, sql_state |
| `alloc_desc_after_disconnect` | `alloc_desc` | `SQLAllocHandle(SQL_HANDLE_DESC, dbc, &desc)` | `SQL_ERROR` | `08003` | return, sql_state |
| `alloc_desc_null_output` | `alloc_desc_null_output` | `SQLAllocHandle(SQL_HANDLE_DESC, dbc, NULL)` | `SQL_ERROR` | `HY009` | return, sql_state |
| `free_desc_handle` | `free_desc_desc` | `SQLFreeHandle(SQL_HANDLE_DESC, desc)` | `SQL_SUCCESS` | — | return |
| `free_desc_handle_twice` | `free_desc_desc` | `SQLFreeHandle(SQL_HANDLE_DESC, desc)` | `SQL_SUCCESS` | — | return |
| `free_desc_handle_twice` | `free_desc_desc_2` | `SQLFreeHandle(SQL_HANDLE_DESC, desc)` (stale) | `SQL_INVALID_HANDLE` | — | return |
| `free_dbc_with_live_desc` | `free_dbc_dbc` | `SQLFreeHandle(SQL_HANDLE_DBC, dbc)` | `SQL_ERROR` | `HY010` | return, sql_state |
| `disconnect_with_live_desc` | `disconnect` | `SQLDisconnect(dbc)` with a live descriptor | `SQL_SUCCESS` | — | return, sql_state |
| `alloc_desc_from_env_parent` | `alloc_desc` | `SQLAllocHandle(SQL_HANDLE_DESC, env, &desc)` | `SQL_INVALID_HANDLE` | — | return |
| `alloc_desc_from_null_parent` | `alloc_desc` | `SQLAllocHandle(SQL_HANDLE_DESC, NULL, &desc)` | `SQL_INVALID_HANDLE` | — | return |

No native error or message text is matched. The `08003` diagnostic is the
Driver Manager's "Connection not open"; the `HY009` and `HY010` diagnostics are
also Driver Manager text.

## Explicit-descriptor lifecycle (pinned by the capture)

1. Allocate only from an open connection. A connection that is allocated but
   not connected, or was disconnected, yields `SQL_ERROR`/`08003`.
2. A live descriptor is a subsidiary handle of its connection: freeing the
   connection is `SQL_ERROR`/`HY010` until the descriptor is freed.
3. `SQLDisconnect` drops the connection's descriptors implicitly and succeeds
   while a descriptor is live. The dropped handle must not be used afterwards:
   the reference says the Driver Manager does not validate handles, so a
   post-disconnect `SQLFreeHandle` would be undefined behavior and can
   access-violate. The scenario therefore captures only the defined disconnect,
   and the host's own invalidation (the stale token is `SQL_INVALID_HANDLE`)
   stays covered by the direct-FFI descriptor conformance test
   (`test-harness/tests/descriptor_handles.rs`), which bypasses the Driver
   Manager. This matches the statement invalidation rule (D1) and the
   reference's statement that disconnect drops both statements and descriptors.
4. An explicitly freed descriptor is gone: a second free is
   `SQL_INVALID_HANDLE`.
5. Descriptors carry their own diagnostics and their own parent token; parent
   handles never inherit diagnostics from a child.

## Replay plan

- `DriverApi` methods needed: `alloc_handle(SQL_HANDLE_DESC, dbc)` and
  `free_handle(SQL_HANDLE_DESC, desc)`. Both exports are already the existing
  generic `SQLAllocHandle`/`SQLFreeHandle`; no new export and no `DriverApi`
  method name is added. The replay runner needs descriptor-handle support:
  - add `SQL_HANDLE_DESC` to `handle_type_code` and to the
    `alloc_handle`/`ReplayState` match arms, with a `desc` slot and a
    `remember_desc` path;
  - resolve the handle name `"desc"` in `ReplayState::handle`;
  - free the descriptor in `teardown` before the statement, connection, and
    environment (mirroring the capture tool's `Cleanup`).
- Replay test location and scenario filter: the golden replay runs in
  `test-harness/tests/function_baseline_replay.rs` through
  `function_baseline_replay::replay_document` against the mock sidecar; the
  harness CLI `--replay` runs the same set. No scenario filter is added.
- `PENDING_REPLAY` entries this spec adds (fixture commit):
  - `alloc_desc_on_connected_connection`
  - `alloc_desc_on_allocated_connection`
  - `alloc_desc_after_disconnect`
  - `free_desc_handle`
  - `free_dbc_with_live_desc`
  - `disconnect_with_live_desc`

  Reason for all six: "descriptor handle allocation/free lands with the
  foundation implementation". These calls are already in `SUPPORTED_CALLS`, so
  without explicit entries `classify_scenario` would treat them as replayable
  and the mock replay would fail on the missing `SQL_HANDLE_DESC` mapping. The
  entries keep the fixture commit green (`explicit_pending_entries_still_fail_replay`
  validates that they still fail against the pre-foundation host).

  The implementation commit removes all six entries and adds the six names to
  the golden set in `replayable_scenarios_are_the_expected_set`
  (`test-harness/src/function_baseline_replay.rs`); the staleness test names each
  entry that is left behind after it goes green.
- Scenarios not replayed by policy and with no `PENDING_REPLAY` entry:
  `alloc_desc_null_output`, `free_desc_handle_twice`,
  `alloc_desc_from_env_parent`, and `alloc_desc_from_null_parent` are
  `portability == "dm"`: the Driver Manager screens the null output pointer,
  the stale handle, and the wrong-type/null input handle before the driver sees
  the call.
- Assertions: `step_matches` over the steps in the tables above; setup steps
  are skipped. The golden set is unchanged by the fixture commit apart from the
  six pending entries. `disconnect_with_live_desc` has a single assert step
  (`disconnect`) after the fixture correction that removed the undefined
  post-disconnect free; the replay runner's teardown frees the remembered
  descriptor against the host, which returns `SQL_INVALID_HANDLE` and never
  reaches the Driver Manager.
- Expected outcomes after implementation: all six pending scenarios replay
  green against the host (all are host-local and send nothing to the sidecar);
  the four dm scenarios remain reference-only.
- No timeout/cancel test is added: descriptor allocation and free are
  host-local and cross no process boundary, so DoD #10's pending timeout note
  does not apply to this slice.

## Conflicts / pending

- **Freed-connection invalid-parent cannot be captured.** The brief's
  "invalid parent (e.g. environment or freed connection)" alternative through a
  freed connection handle access-violates (`0xC0000005`) inside the Windows
  Driver Manager: `SQLAllocHandle(SQL_HANDLE_DESC, freed_dbc, ptr)` dereferences
  the stale handle. The reference says an application must not use a handle
  after it is freed and the Driver Manager does not check validity, so this is
  undefined behavior rather than a defined SQLSTATE. The catalog instead pins
  the two defined invalid-parent cases (a valid environment handle and a null
  handle), both `SQL_INVALID_HANDLE`. Recommend recording the capture
  limitation in `docs/archive/deferred.md`; no driver behavior changes.
- **Driver-Manager origin of `SQL_INVALID_HANDLE`.** The capture heuristic
  labels the invalid-parent allocation `origin: "dm"` (advisory only).
  `disconnect_with_live_desc` is `flex/portable` because disconnect is a host
  operation; it now asserts only the successful disconnect, and the host's
  post-disconnect invalidation is pinned below the Driver Manager by the
  descriptor conformance test. The explicit-free stale handle
  (`free_desc_handle_twice`) stays `dm`, matching
  `free_handle_stmt_double_free`. The null output pointer and wrong-type/null
  input handle are DM-screened and stay `dm`.
- **No reference-vs-capture semantic conflict.** `08003`, `HY009`, `HY010`,
  `SQL_SUCCESS`, and `SQL_INVALID_HANDLE` all match the reference's defined
  paths for this slice.
- **Descriptor lifetime captured before it is pinned (ADR 0003).** Freeing a
  connection with live descriptors (`HY010`) and disconnect dropping descriptors
  (`SQL_INVALID_HANDLE`) are now pinned by this capture; the host must implement
  both. Binding a descriptor to a statement and all field access remain future
  work (`SQLBindCol`/`SQLBindParameter`), as does `HY017`.
