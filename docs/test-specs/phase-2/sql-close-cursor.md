# SQLCloseCursor (Phase 2)

This spec covers `SQLCloseCursor`, the cursor-state paths it distinguishes from
`SQLFreeStmt(SQL_CLOSE)`, the invalid, stale, and disconnected statement
states, and the D17 follow-up that releases the sidecar cursor. The behavior was
captured from `odbc32.dll` (the Windows Driver Manager) against the SQL Server
driver (`SQLSRV32.DLL` 10.00.26100, DBMS 16.00.4245); the fixture is the Phase
0a capture batch plus seven scenarios appended to the end of the `Statement`
domain list. The entrypoint and its six flex/portable scenarios replay green.

The D19 wire-neutral close is superseded by the D17 follow-up in this fixture
commit: a host cursor close now sends the additive `FreeCursorRequest` to the
sidecar (see "Sidecar cursor release"). Returns and SQLSTATEs below are
unchanged; the wire message adds no captured outcome.

## Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlclosecursor-function?view=sql-server-ver17
- Related:
  [SQLFreeStmt](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlfreestmt-function?view=sql-server-ver17),
  [SQLGetInfo](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetinfo-function?view=sql-server-ver17)
  (for the D17 `SQL_MAX_CONCURRENT_ACTIVITIES` semantics),
  [SQLFetch](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlfetch-function?view=sql-server-ver17),
  [SQLExecDirect](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlexecdirect-function?view=sql-server-ver17)

Signature:

```c
SQLRETURN SQLCloseCursor(SQLHSTMT StatementHandle);
```

`StatementHandle` is the only argument. The reference returns
`SQL_SUCCESS`, `SQL_SUCCESS_WITH_INFO`, `SQL_ERROR`, or
`SQL_INVALID_HANDLE`.

## Reference digest

Verbatim from the pages above (fetched once for this fixture commit). Do not
paraphrase.

### SQLCloseCursor — Returns

SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_ERROR, or SQL\_INVALID\_HANDLE.

### SQLCloseCursor — SQLSTATE

When **SQLCloseCursor** returns SQL\_ERROR or SQL\_SUCCESS\_WITH\_INFO, an
associated SQLSTATE value may be obtained by calling **SQLGetDiagRec** with a
*HandleType* of SQL\_HANDLE\_STMT and a *Handle* of *StatementHandle*. The
following table lists the SQLSTATE values commonly returned by
**SQLCloseCursor** and explains each one in the context of this function; the
notation "(DM)" precedes the descriptions of SQLSTATEs returned by the Driver
Manager. The return code associated with each SQLSTATE value is SQL\_ERROR,
unless noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 24000 | Invalid cursor state | No cursor was open on the *StatementHandle*. (This is returned only by an ODBC 3.*x* driver.) |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for the connection handle associated with the *StatementHandle* and was still executing when this function was called. (DM) An asynchronously executing function was called for the *StatementHandle* and was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for the *StatementHandle* and returned SQL\_NEED\_DATA. This function was called before data was sent for all data-at-execution parameters or columns. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see [SQLEndTran Function](sqlendtran-function). |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL\_ATTR\_CONNECTION\_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver associated with the *StatementHandle* does not support the function. |

### SQLCloseCursor — Argument rules and comments

*StatementHandle* [Input] Statement handle.

**SQLCloseCursor** returns SQLSTATE 24000 (Invalid cursor state) if no cursor
is open. Calling **SQLCloseCursor** is equivalent to calling **SQLFreeStmt**
with the SQL\_CLOSE option, with the exception that **SQLFreeStmt** with
SQL\_CLOSE has no effect on the application if no cursor is open on the
statement, while **SQLCloseCursor** returns SQLSTATE 24000 (Invalid cursor
state).

If an ODBC 3.*x* application working with an ODBC 2.*x* driver calls
**SQLCloseCursor** when no cursor is open, SQLSTATE 24000 (Invalid cursor
state) is not returned, because the Driver Manager maps **SQLCloseCursor** to
**SQLFreeStmt** with SQL\_CLOSE.

### SQLFreeStmt — Returns

SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_ERROR, or SQL\_INVALID\_HANDLE.

### SQLFreeStmt — SQLSTATE

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. This asynchronous function was still executing when **SQLFreeStmt** was called. (DM) **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** was called for the *StatementHandle* and returned SQL\_PARAM\_DATA\_AVAILABLE. This function was called with *Option* set to SQL\_RESET\_PARAMS before data was retrieved for all streamed parameters. (DM) An asynchronously executing function was called for the *StatementHandle* and was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for the *StatementHandle* and returned SQL\_NEED\_DATA. This function was called before data was sent for all data-at-execution parameters or columns. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY092 | Option type out of range | (DM) The value specified for the argument *Option* was not: SQL\_CLOSE SQL\_DROP SQL\_UNBIND SQL\_RESET\_PARAMS |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL\_ATTR\_CONNECTION\_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver associated with the *StatementHandle* does not support the function. |

### SQLFreeStmt — Argument rule for SQL_CLOSE

SQL\_CLOSE: Closes the cursor associated with *StatementHandle* (if one was
defined) and discards all pending results. The application can reopen this
cursor later by executing a **SELECT** statement again with the same or
different parameter values. If no cursor is open, this option has no effect for
the application. **SQLCloseCursor** can also be called to close a cursor. For
more information, see [Closing the Cursor](../develop-app/closing-the-cursor).

### SQLGetInfo — SQL_MAX_CONCURRENT_ACTIVITIES (D17)

| InfoType | Description |
| --- | --- |
| SQL\_MAX\_CONCURRENT\_ACTIVITIES | 1.0 — An SQLUSMALLINT value that specifies the maximum number of active statements that the driver can support for a connection. A statement is defined as active if it has results pending, with the term "results" meaning rows from a **SELECT** operation or rows affected by an **INSERT**, **UPDATE**, or **DELETE** operation (such as a row count), or if it is in a NEED\_DATA state. This value can reflect a limitation imposed by either the driver or the data source. If there is no specified limit or the limit is unknown, this value is set to zero. This *InfoType* has been renamed for ODBC 3.0 from the ODBC 2.0 *InfoType* SQL\_ACTIVE\_STATEMENTS. |

All calls to **SQLGetInfo** require an open connection, except when the
*InfoType* is SQL\_ODBC\_VER, which returns the version of the Driver Manager.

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
already models this as `Statement::cursor` (`Mutex<Option<Cursor>>`):

- `SQLCloseCursor` with `cursor: Some(_)` sets it to `None` and returns
  `SQL_SUCCESS`, after a successful `FreeCursorRequest`.
- `SQLCloseCursor` with `cursor: None` returns `SQL_ERROR`/`24000` and leaves
  it `None`; it sends nothing.
- `SQLFreeStmt(SQL_CLOSE)` with `cursor: Some(_)` clears it and returns
  `SQL_SUCCESS`, after a successful `FreeCursorRequest`; with `cursor: None` it
  succeeds with no effect and sends nothing.
- `SQLFetch` afterwards finds no cursor and returns `SQL_ERROR`/`HY010`
  (existing behavior).
- `SQLExecDirect` on the same statement replaces the cursor and succeeds, so
  the statement is re-executable.

The host clears the buffered cursor only after a successful release. If the
release fails, the buffered cursor stays open and the diagnostic is reported,
so a retry can release it. No object lock is held across the round trip.

## Sidecar cursor release

`SQLCloseCursor` and `SQLFreeStmt(SQL_CLOSE)` send a new additive
`FreeCursorRequest { uint64 connection_id = 1; uint64 statement_id = 2; }`
(`proto/statement.proto`) as envelope entry `free_cursor = 40` in
`Request.oneof body`; the reply is `Response.operation = 11`
(`OperationResponse`). It is additive and does not bump the protocol version,
the same precedent as `set_attribute = 38` / `get_attribute = 39`.

The host sends it only when a cursor is actually open (its buffered
result/cursor is `Some`):

- `SQLCloseCursor` with a cursor sends `free_cursor`.
- `SQLCloseCursor` with no cursor stays local: `SQL_ERROR`/`24000`, no request.
- `SQLFreeStmt(SQL_CLOSE)` with a cursor sends `free_cursor`.
- `SQLFreeStmt(SQL_CLOSE)` with no cursor stays local: `SQL_SUCCESS`, no
  effect, no request.

Sidecar semantics: release the statement's active-cursor slot, its pending
fetch page, its catalog cursor, and its static snapshot. Preserve the prepared
text, the retained direct-execute text, and the statement attributes (close is
not free). The call is idempotent: a statement that holds nothing returns
success.

D17 follows from this: the sidecar now releases the connection's
active-statement slot on close, so a second statement can execute after a close
instead of only after `SQLFreeHandle(SQL_HANDLE_STMT)`. The host still does not
duplicate the busy check.

## Failure and timeout mapping

The release is a statement call and uses the same cross-process mapping as
`SQLExecDirect`/`SQLFetch`:

- A sidecar error reply is mapped through `OperationResponse` (its SQLSTATE and
  message), and the buffered cursor stays open.
- A transport failure is `SQL_ERROR`/`08S01` and shuts the sidecar down; the
  buffered cursor stays open.
- A missed request deadline is `SQL_ERROR`/`HYT00` (the query-operation
  deadline, `SQL_ATTR_QUERY_TIMEOUT`); the buffered cursor stays open.

The reference's `SQLCloseCursor` SQLSTATE table has no `08S01` or `HYT00`
(and `SQLFreeStmt`'s table has neither); these are the driver's cross-process
mapping, consistent with `SQLExecDirect`/`SQLFetch`, not a capture deviation.
No SQL Server capture can observe a transport failure, so none is invented; the
timeout/cancel test stays pending on #1 (Definition of Done item 10).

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
commit. The existing `docs/archive/deferred.md` item on `SQLFetch`/`SQLGetData`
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

- `DriverApi` methods needed: none new. The existing `close_cursor(stmt)` and
  `free_stmt(handle, option)` methods and their arms in
  `test-harness/src/function_baseline_replay.rs::execute_step` already resolve
  the `handle` argument through `ReplayState::handle`. `SQLCloseCursor` and
  `SQLFreeStmt` are already in `SUPPORTED_CALLS`. The coder adds only the host's
  `free_cursor` send; the replay fixture needs no runner change.
- Replay test location and scenario filter: the golden replay in
  `test-harness/tests/function_baseline_replay.rs`
  (`function_baselines_replay_against_the_mock`) drives
  `function_baseline_replay::replay_document` against the mock sidecar; the
  harness CLI runs the same set with `--replay`.
- `PENDING_REPLAY` entries this spec adds or removes: **none**. The two entries
  added by this fixture commit belong to the Phase 5 concurrency spec
  (`concurrency_limit_close_cursor_releases` and
  `concurrency_limit_free_stmt_close_releases`,
  reason `cursor release wire not implemented; remove when implemented`); the
  coder removes them when the host and mock send/handle `free_cursor`.
- Assertions: `step_matches` over the steps above; setup steps are skipped.
- Golden totals: all six flex/portable close-cursor scenarios already replay
  green and stay in the golden pin; this fixture commit does not change the
  golden set. The catalog grows from **866 to 868** scenarios only with the two
  Phase 5 concurrency scenarios, which are explicit pending (see their spec), so
  explicit pending grows by two and no Phase 2 outcome changes.
- If a close scenario stops matching the capture after the release lands, do not
  delete a matched field: add it to `PENDING_REPLAY` with the deviation reason
  and record it in `docs/archive/deferred.md`.

Per-scenario outcome:

| Scenario | Classification | Outcome |
|---|---|---|
| `close_cursor_without_cursor` | flex / portable | golden; replays green (`SQL_ERROR`/`24000`, no request). |
| `close_cursor_after_execute` | flex / portable | golden; replays green (cursor open after execute, close succeeds and sends the release). |
| `close_cursor_twice` | flex / portable | golden; replays green (first close succeeds and releases, second is `24000` with no request). |
| `close_cursor_then_execute` | flex / portable | golden; replays green (close then re-execute succeeds). |
| `close_cursor_after_disconnect` | flex / portable | golden; replays green (D1 invalidation makes the close `SQL_INVALID_HANDLE`). |
| `close_cursor_invalid_handle` | flex / dm | never replayed: the Driver Manager screens the null handle; reference-only. |
| `close_cursor_after_free` | flex / dm | never replayed: use after free, screened by the Driver Manager; reference-only. |
| `close_cursor_then_fetch` | flex / portable | golden; replays green (close succeeds and releases, next fetch is `HY010`). |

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
- **The D19 wire-neutral close is superseded.** The open `docs/archive/deferred.md`
  items "SQL_CLOSE and SQLCloseCursor do not release sidecar cursor state" and
  "The sidecar static snapshot is not released on cursor close" are resolved by
  the D17 `FreeCursorRequest` in this fixture commit. The host sends it only
  when a cursor is open; the sidecar releases the active-cursor slot, pending
  page, catalog cursor, and static snapshot while preserving prepared text,
  retained direct-execute text, and attributes. The coder and reviewer close
  those items when the implementation lands.
- **No replay pending for the close paths.** The six flex/portable close
  scenarios are already golden and stay green; this spec adds no
  `PENDING_REPLAY` entry. The release wire does not change any captured return
  or SQLSTATE, so no comparison changes.
- **No timeout/cancel test.** The release now crosses the transport, but the
  reference lists no `08S01` or `HYT00` for `SQLCloseCursor`/`SQLFreeStmt`; the
  driver maps a transport failure to `SQL_ERROR`/`08S01` and a missed deadline
  to `SQL_ERROR`/`HYT00`, consistent with `SQLExecDirect`/`SQLFetch`. No SQL
  Server capture can observe either, so no scenario invents one. The
  timeout/cancel test remains pending on #1 (ADR 0002, Definition of Done item
  10); a close-cancel test is the same follow-up.
