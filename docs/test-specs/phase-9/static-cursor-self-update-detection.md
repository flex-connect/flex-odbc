# Static cursor self-update detection, SQLGetInfo cursor capabilities, and SQLSetPos row locks (Phase 9)

This is the merged task `static-cursor-self-update-detection`. It closes
`DEF-2026-12-07-static-cursors-do-not-detect-their-own-c`,
`DEF-2026-12-08-sqlgetinfo-cursor-values-are-sql-server` (the host values now
follow the standard masks below; the SQL Server capture stays a documented
deviation), `DEF-2026-12-22-sqlgetinfo-ca1-bit-values`, and
`DEF-2026-12-22-sqlsetpos-follow-up-refresh-failure-tests`.

Everything here is **host-only and reference-derived**. There is no SQL Server
capture, no `ScenarioDefinition`, no `REQUIRED_SCENARIOS` name, and no
`test-data/expected` entry. Do not add a `tools/sqlserver-baseline` scenario and
do not edit `function-baselines.json`, `query-baselines.json`, or
`test-data/expected/*`. The SQL Server cursor-capability capture is the
existing documented deviation (`DEF-2026-12-08-sqlgetinfo-cursor-values-are-sql-server`);
the host reports the standard capability-gated values, never the SQL Server
values.

## Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetpos-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetinfo-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlfetchscroll-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlfetch-function?view=sql-server-ver17

## Reference digest

Verbatim from the pages above (fetched for the Phase 9 specs; the same digests
are kept in `sqlsetpos.md` and `sql-fetch-scroll.md`). The exact bit values
below are the Windows SDK `um/sqlext.h` values (the SQLGetInfo page's
alphabetical table was truncated before `SQL_STATIC_CURSOR_ATTRIBUTES2`, so the
bit names come from the retrieved page and the values from `um/sqlext.h`).

### Returns (SQLSetPos)

> SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_NEED\_DATA,
> SQL\_STILL\_EXECUTING, SQL\_ERROR, or SQL\_INVALID\_HANDLE.

### Returns (SQLGetInfo)

> SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_ERROR, or
> SQL\_INVALID\_HANDLE.

### SQLSTATE (SQLSetPos rows relied on, verbatim)

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01001 | Cursor operation conflict | The *Operation* argument was SQL\_DELETE or SQL\_UPDATE, and no rows or more than one row were deleted or updated. ... (Function returns SQL\_SUCCESS\_WITH\_INFO.) The *Operation* argument was SQL\_DELETE or SQL\_UPDATE, and the operation failed because of optimistic concurrency. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 01004 | String data right truncation | The *Operation* argument was SQL\_REFRESH, and string or binary data returned for a column or columns with a data type of SQL\_C\_CHAR or SQL\_C\_BINARY resulted in the truncation of nonblank character or non-NULL binary data. |
| 07006 | Restricted data type attribute violation | The data value of a column in the result set could not be converted to the data type specified by *TargetType* in the call to **SQLBindCol**. |
| 07009 | Invalid descriptor index | The argument *Operation* was SQL\_REFRESH or SQL\_UPDATE, and a column was bound with a column number greater than the number of columns in the result set. |
| 21S02 | Degree of derived table does not match column list | The argument *Operation* was SQL\_UPDATE, and no columns were updatable because all columns were either unbound, read-only, or the value in the bound length/indicator buffer was SQL\_COLUMN\_IGNORE. |
| 24000 | Invalid cursor state | The *StatementHandle* was in an executed state, but no result set was associated with the *StatementHandle*. (DM) A cursor was open on the *StatementHandle*, but **SQLFetch** or **SQLFetchScroll** had not been called. A cursor was open on the *StatementHandle*, and **SQLFetch** or **SQLFetchScroll** had been called, but the cursor was positioned before the start of the result set or after the end of the result set. The argument *Operation* was SQL\_DELETE, SQL\_REFRESH, or SQL\_UPDATE, and the cursor was positioned before the start of the result set or after the end of the result set. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. ... |
| HY010 | Function sequence error | (DM) ... (DM) The specified *StatementHandle* was not in an executed state. The function was called without first calling **SQLExecDirect**, **SQLExecute**, or a catalog function. ... |
| HY090 | Invalid string or buffer length | The *Operation* argument was SQL\_UPDATE, a data value was a null pointer, and the column length value was not 0, SQL\_DATA\_AT\_EXEC, SQL\_COLUMN\_IGNORE, SQL\_NULL\_DATA, or less than or equal to SQL\_LEN\_DATA\_AT\_EXEC\_OFFSET. ... |
| HY092 | Invalid attribute identifier | (DM) The value specified for the *Operation* argument was invalid. (DM) The value specified for the *LockType* argument was invalid. The *Operation* argument was SQL\_UPDATE or SQL\_DELETE, and the SQL\_ATTR\_CONCURRENCY statement attribute was SQL\_ATTR\_CONCUR\_READ\_ONLY. |
| HY107 | Row value out of range | The value specified for the argument *RowNumber* was greater than the number of rows in the rowset. |
| HY109 | Invalid cursor position | The cursor associated with the *StatementHandle* was defined as forward-only, so the cursor could not be positioned within the rowset. ... The *Operation* argument was SQL\_UPDATE, SQL\_DELETE, or SQL\_REFRESH, and the row identified by the *RowNumber* argument had been deleted or had not been fetched. (DM) The *RowNumber* argument was 0, and the *Operation* argument was SQL\_POSITION. ... |
| HYC00 | Optional feature not implemented | The driver or data source does not support the operation requested in the *Operation* argument or the *LockType* argument. |
| HYT00 | Timeout expired | The query timeout period expired before the data source returned the result set. ... |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. ... |

### SQLSTATE (SQLGetInfo rows relied on, verbatim)

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01004 | String data, right truncated | The buffer \**InfoValuePtr* was not large enough to return all the requested information. ... (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 08003 | Connection not open | (DM) The type of information requested in *InfoType* requires an open connection. ... |
| HY090 | Invalid string or buffer length | (DM) The value specified for argument *BufferLength* was less than 0. ... |
| HY096 | Information type out of range | The value specified for the argument *InfoType* was not valid for the version of ODBC supported by the driver. |
| HYC00 | Optional field not implemented | The value specified for the argument *InfoType* was a driver-specific value that is not supported by the driver. |

### Operation rules (SQLSetPos, verbatim)

> | *Operation*argument | Operation |
> | --- | --- |
> | SQL\_POSITION | The driver positions the cursor on the row specified by *RowNumber*. The contents of the row status array pointed to by the SQL\_ATTR\_ROW\_OPERATION\_PTR statement attribute are ignored for the SQL\_POSITION *Operation*. |
> | SQL\_REFRESH | The driver positions the cursor on the row specified by *RowNumber* and refreshes data in the rowset buffers for that row. ... A successful refresh with **SQLSetPos** will not change a row status of SQL\_ROW\_DELETED. ... A successful refresh with **SQLSetPos** will change a row status of SQL\_ROW\_ADDED to SQL\_ROW\_SUCCESS (if the row status array exists). A successful refresh with **SQLSetPos** will change a row status of SQL\_ROW\_UPDATED to the row's new status (if the row status array exists). If an error occurs in a **SQLSetPos** operation on a row, the row status is set to SQL\_ROW\_ERROR (if the row status array exists). ... |
> | SQL\_UPDATE | The driver positions the cursor on the row specified by *RowNumber* and updates the underlying row of data with the values in the rowset buffers (the *TargetValuePtr* argument in **SQLBindCol**). ... After updating the row, the driver changes the corresponding element of the row status array to SQL\_ROW\_UPDATED or SQL\_ROW\_SUCCESS\_WITH\_INFO (if the row status array exists). ... |
> | SQL\_DELETE | The driver positions the cursor on the row specified by *RowNumber* and deletes the underlying row of data. It changes the corresponding element of the row status array to SQL\_ROW\_DELETED. After the row has been deleted, the following are not valid for the row: positioned update and delete statements, calls to **SQLGetData**, and calls to **SQLSetPos** with *Operation* set to anything except SQL\_POSITION. ... |

### LockType rules (SQLSetPos, verbatim)

> The *LockType* argument specifies the lock state of the row after
> **SQLSetPos** has been executed. If the driver is unable to lock the row
> either to perform the requested operation or to satisfy the *LockType*
> argument, it returns SQL\_ERROR and SQLSTATE 42000 (Syntax error or access
> violation).
>
> | *LockType*argument | Lock type |
> | --- | --- |
> | SQL\_LOCK\_NO\_CHANGE | The driver or data source ensures that the row is in the same locked or unlocked state as it was before **SQLSetPos** was called. ... |
> | SQL\_LOCK\_EXCLUSIVE | The driver or data source locks the row exclusively. ... |
> | SQL\_LOCK\_UNLOCK | The driver or data source unlocks the row. |

Lock state persists until `SQL_LOCK_UNLOCK`, statement close/free, or cursor
close (the driver-defined lifetime; the reference says the lock is held until
the transaction ends or the cursor is closed, and flex's snapshot lock ends
with the cursor).

### Status array rules (SQLSetPos, verbatim)

> The row status array ... contains status values for each row of data in the
> rowset. The driver sets the status values in this array after a call to
> **SQLFetch**, **SQLFetchScroll**, **SQLBulkOperations**, or **SQLSetPos**.
> ...
> If an error occurs that pertains to a single row, the driver:
> - Sets the element for the row in the row status array pointed to by the
>   SQL\_ATTR\_ROW\_STATUS\_PTR statement attribute to SQL\_ROW\_ERROR.
> - Posts one or more additional SQLSTATEs for the error in the error queue and
>   sets the SQL\_DIAG\_ROW\_NUMBER field in the diagnostic data structure.

### Fetch row status array (SQLFetch, verbatim)

> **SQL\_ROW\_UPDATED**: The row was successfully fetched and has changed since
> it was last fetched from this result set. If the row is fetched again from
> this result set or is refreshed by SQLSetPos, the status is changed to the
> row's new status.
>
> **SQL\_ROW\_DELETED**: The row has been deleted since it was last fetched
> from this result set.

`SQLFetchScroll` "sets the row status array in the same manner as SQLFetch".

### Static cursor self-change rules (SQLFetchScroll / SQLFetch / SQLGetInfo)

The reference defines a static cursor as insensitive to other cursors' changes
but reports the cursor's own positioned UPDATE, DELETE, and ADD changes in the
row status array (`SQL_ROW_UPDATED`, `SQL_ROW_DELETED`, `SQL_ROW_ADDED`) on a
subsequent fetch; a fetched updated row carries the current cells, and a
deleted row remains visible to the static cursor until the next fetch (no
packing). The row status array is the only place the fetch reports this; the
function returns `SQL_SUCCESS` when the rows otherwise fetch successfully.
Per the SQLFetch row status text, the updated mark is reported once: the fetch
that includes the row changes its status to the row's new status (a conversion
warning/error outcome consumes the mark and reports `SQL_ROW_SUCCESS_WITH_INFO`
/`SQL_ROW_ERROR`). The deleted mark persists across fetches until cursor close
(SQLSetPos refresh does not change `SQL_ROW_DELETED`).

> **SQL\_ROW\_UPDATES** (1.0) A character string: "Y" if a keyset-driven or
> mixed cursor maintains row versions or values for all fetched rows and
> therefore can detect any updates that were made to a row by any user since
> the row was last fetched. (This applies only to updates, not to deletions or
> insertions.) The driver can return the SQL\_ROW\_UPDATED flag to the row
> status array when **SQLFetchScroll** is called. Otherwise, "N".

`SQL_STATIC_SENSITIVITY` is the obsolete ODBC 2.x bitmask with
`SQL_SS_ADDITIONS = 0x1`, `SQL_SS_DELETIONS = 0x2`, and `SQL_SS_UPDATES = 0x4`
(`um/sqlext.h`); `SQL_STATIC_CURSOR_ATTRIBUTES1`/`2` use the standard CA1/CA2
values below (`um/sqlext.h`):

| Bit | Value |
| --- | --- |
| `SQL_CA1_LOCK_NO_CHANGE` | `0x00000040` |
| `SQL_CA1_LOCK_EXCLUSIVE` | `0x00000080` |
| `SQL_CA1_LOCK_UNLOCK` | `0x00000100` |
| `SQL_CA1_POS_POSITION` | `0x00000200` |
| `SQL_CA1_POS_UPDATE` | `0x00000400` |
| `SQL_CA1_POS_DELETE` | `0x00000800` |
| `SQL_CA1_POS_REFRESH` | `0x00001000` |
| `SQL_CA1_BULK_ADD` | `0x00010000` |
| `SQL_CA1_BULK_UPDATE_BY_BOOKMARK` | `0x00020000` |
| `SQL_CA1_BULK_DELETE_BY_BOOKMARK` | `0x00040000` |
| `SQL_CA1_BULK_FETCH_BY_BOOKMARK` | `0x00080000` |
| `SQL_CA2_LOCK_CONCURRENCY` | `0x00000002` |
| `SQL_CA2_SENSITIVITY_ADDITIONS` | `0x00000010` |
| `SQL_CA2_SENSITIVITY_DELETIONS` | `0x00000020` |
| `SQL_CA2_SENSITIVITY_UPDATES` | `0x00000040` |
| `SQL_CA2_MAX_ROWS_SELECT` | `0x00000080` |
| `SQL_CA2_MAX_ROWS_CATALOG` | `0x00000800` |
| `SQL_CA2_CRC_EXACT` | `0x00002000` |
| `SQL_CA2_CRC_APPROXIMATE` | `0x00004000` |

## Design pins

- **Self-change tracking.** The host cursor keeps the static cursor's own
  positioned changes: `SQLSetPos(SQL_UPDATE)` marks the row updated;
  `SQLSetPos(SQL_DELETE)` marks it deleted (overriding an earlier update);
  `SQLSetPos(SQL_REFRESH)` clears an updated mark (the row's status becomes
  `SQL_ROW_SUCCESS`) and never clears a deleted mark (REFRESH on a deleted row
  is `HY109`). Bulk changes use the same marks: `SQLBulkOperations` with
  `SQL_UPDATE_BY_BOOKMARK`, and multirow `SQLSetPos(0, SQL_UPDATE)`, mark the
  row updated; `SQLBulkOperations` with `SQL_FETCH_BY_BOOKMARK`, and multirow
  `SQLSetPos(0, SQL_REFRESH)`, clear the updated mark; `SQLBulkOperations` with
  `SQL_DELETE_BY_BOOKMARK`, and multirow `SQLSetPos(0, SQL_DELETE)`, mark the
  row deleted. `SQLSetPos(SQL_ADD)`/`SQLBulkOperations(SQL_ADD)` report
  `SQL_ROW_ADDED` in the call's own status array; inserted rows do not join the
  snapshot fetch order (ADR 0040), so fetch-time `SQL_ROW_ADDED` is not
  applicable and `SQL_CA2_SENSITIVITY_ADDITIONS`/`SQL_SS_ADDITIONS` stay clear.
- **Fetch statuses.** `SQLFetchScroll`, `SQLFetch`, and `SQLExtendedFetch`
  report `SQL_ROW_UPDATED` for an own-updated row and `SQL_ROW_DELETED` for an
  own-deleted row in the status array. Updated rows are written with the
  current cells (bound buffers plus `SQLGetData`); deleted rows are not written
  to bound buffers, set their indicator untouched, `SQLGetData` on the
  positioned deleted row is `HY109`, and the row counts toward rows fetched.
  The updated mark is consumed by the fetch that includes the row, regardless
  of the row's outcome (success, warning, or error): that fetch reports
  `SQL_ROW_UPDATED` for a success outcome, or `SQL_ROW_SUCCESS_WITH_INFO`/
  `SQL_ROW_ERROR` for a warning/error outcome, and a later fetch reports
  `SQL_ROW_SUCCESS` (or the row's new status) unless the row is updated again.
  The deleted mark persists across fetches and repositions until cursor close
  (a static cursor does not pack deleted rows; SQLSetPos refresh does not
  change `SQL_ROW_DELETED`). A conversion warning/error keeps
  `SQL_ROW_SUCCESS_WITH_INFO`/`SQL_ROW_ERROR` over the own-change status.
  `SQL_ROW_UPDATED`/`SQL_ROW_DELETED` are normal successful statuses: a rowset
  with only those returns `SQL_SUCCESS` (the reference does not define a
  warning for a static cursor's own change).
- **SQLGetInfo gate.** The static cursor capability plus positioned updates
  (`supports_static_cursor && supports_set_pos`, 6 && 11) enables:
  `SQL_ROW_UPDATES` `"Y"`, `SQL_STATIC_SENSITIVITY =
  SQL_SS_UPDATES | SQL_SS_DELETIONS` (`0x6`),
  `SQL_STATIC_CURSOR_ATTRIBUTES2` sensitivity bits
  `SQL_CA2_SENSITIVITY_UPDATES | SQL_CA2_SENSITIVITY_DELETIONS` (`0x60`), and
  `SQL_STATIC_CURSOR_ATTRIBUTES1` lock bits
  `SQL_CA1_LOCK_EXCLUSIVE | SQL_CA1_LOCK_UNLOCK` (`0x180`). Without the gate
  (static without positioned updates, or no static cursor), `SQL_ROW_UPDATES`
  is `"N"`, `SQL_STATIC_SENSITIVITY` is 0, and neither lock nor sensitivity
  bits are set. `SQL_STATIC_CURSOR_ATTRIBUTES1` includes
  `SQL_CA1_POS_POSITION` (`0x200`) whenever static is supported.
  With the gate the masks are (standard values):
  - `SQL_STATIC_CURSOR_ATTRIBUTES1`: `NEXT|ABSOLUTE|RELATIVE` (`0x7`) +
    `POS_POSITION` (`0x200`) + bookmarks `BOOKMARK` (`0x8`) + `POS_UPDATE` /
    `POS_DELETE` / `POS_REFRESH` / `LOCK_NO_CHANGE` / `LOCK_EXCLUSIVE` /
    `LOCK_UNLOCK` (`0x1DC0`) = `0x1FCF` with bookmarks, `0x1FC7` without;
    bulk adds `BULK_ADD|BULK_UPDATE_BY_BOOKMARK|BULK_DELETE_BY_BOOKMARK|BULK_FETCH_BY_BOOKMARK`
    (`0xF0000`).
  - `SQL_STATIC_CURSOR_ATTRIBUTES2`: `0x2881` base (forward-only attributes
    `0x881` + `MAX_ROWS_CATALOG` `0x800` + `CRC_EXACT` `0x2000`) +
    `LOCK_CONCURRENCY` `0x2` + sensitivity `0x60` = `0x28E3`.
  - Default static + bookmarks without positioned updates: A1 `0x20F`, A2
    `0x2881`, `SQL_STATIC_SENSITIVITY` 0, `SQL_ROW_UPDATES` `"N"`,
    `SQL_SCROLL_CONCURRENCY` `0x1`. Without bookmarks: A1 `0x207`, A2 `0x2881`.
    With positioned updates: `SQL_SCROLL_CONCURRENCY` `0x3`; A1 `0x1FCF`, A2
    `0x28E3`; `SQL_ROW_UPDATES` `"Y"`, sensitivity `0x6`. Bulk: A1 `0xF1FCF`,
    A2 `0x28E3`; bulk without `supports_set_pos`: A1 `0x8020F`, A2 `0x2881`,
    `SQL_ROW_UPDATES` `"N"`, sensitivity 0, concurrency `0x1`. No static
    cursor: A1 0, A2 0. Forward-only: A1 `0x1`, A2 `0x881`.
- **Row locks.** `SQLSetPos` accepts `SQL_LOCK_EXCLUSIVE` and `SQL_LOCK_UNLOCK`
  when the sidecar advertises `supports_set_pos` (no new hello bit); it sends
  `SetPosRequest` with the operation and raw `lock_type`, including
  `SQL_POSITION` + a non-`SQL_LOCK_NO_CHANGE` lock, which now crosses the wire.
  `SQL_LOCK_NO_CHANGE` + `SQL_POSITION` stays host-local (no request).
  Without `supports_set_pos`, any non-`SQL_LOCK_NO_CHANGE` lock is `HYC00`;
  an unknown lock type is `HY092`. Multirow `SQLSetPos(RowNumber = 0)` with a
  non-`SQL_LOCK_NO_CHANGE` lock is `HYC00` before any request (the bulk request
  carries no lock type; the driver does not support row locks for multirow
  `SQLSetPos`); `SQL_LOCK_NO_CHANGE` is unchanged. `SQLSetPos(SQL_ADD)`
  requires `SQL_LOCK_NO_CHANGE`: in bulk/set-pos mode (which advertises
  `supports_set_pos`) a non-`SQL_LOCK_NO_CHANGE` lock is `HY092` before the
  concurrency check with no `bulk` request, and an unknown lock is `HY092`;
  without `supports_set_pos` it stays `HYC00` from the bulk-write capability
  check (effective bulk write capability requires `supports_set_pos`). The lock applies
  after the operation: `SQL_LOCK_EXCLUSIVE` locks the row (idempotent on an
  already-locked row); `SQL_LOCK_UNLOCK` unlocks it (idempotent on an unlocked
  row); a delete clears the row's lock. Locking a deleted/out-of-range target
  is `HY109` before any request (and sets the status element
  `SQL_ROW_ERROR`); a lock-carrying `SQL_POSITION` on a row that is in the
  snapshot but outside the buffered rowset is `HY109` before any request
  (status element `SQL_ROW_ERROR`, lock not applied), while a buffered row's
  `SQL_POSITION` + lock crosses the wire; `RowNumber` 0 with `SQL_POSITION` +
  lock is `HY109`; a row beyond the rowset is `HY107`. Locking with
  `SQL_POSITION` leaves the status array unchanged (including a warning
  status), and all lock types apply with UPDATE/DELETE/REFRESH. The lock state
  is per static snapshot: closing the cursor and re-executing starts unlocked.
  A lock failure at the sidecar is `42000` (the reference's SQLSTATE).
- **Cross-page UPDATE follow-up REFRESH failures.** A static cursor rowset
  larger than one page (e.g. 600 over `many_rows`, page cap 500) sends UPDATE
  then a follow-up REFRESH for the target row. The host maps every failure
  branch: empty refresh page -> `SQL_ERROR`/`HY000`; non-success
  `OperationStatus::NoData` -> `HY109`; other failed `OperationResponse` ->
  its SQLSTATE (the reply maps through, e.g. `40001`); unexpected response body
  -> `HY000`; transport failure -> `08S01` with the sidecar shutdown; query
  timeout -> `HYT00`; cursor no longer open on the reply -> `HY010`. In every
  branch the target row's status element becomes `SQL_ROW_ERROR`, the other
  rows keep their statuses, and the call returns `SQL_ERROR`.

## Mock sidecar pins (`test-harness/src/bin/mock_sidecar/mod.rs`)

- `set-pos` (and `bulk`) advertise `supports_set_pos`. The static snapshot
  tracks per-row `locked` state and a `set_pos` call counter.
- `set_pos` report lines: `set_pos row=<n> operation=<wire op> lock_type=<n>`
  for every request and `set_pos_state row=<n> locked=<bool> deleted=<bool>`
  after each success. `Position` arrives only when `lock_type` is non-zero.
- Lock behavior: `lock_type` 0 no-op, 1 locks a non-deleted row, 2 unlocks; a
  delete clears the lock; a deleted/out-of-range/zero row is `HY109`; an
  unknown operation/lock is `HY092`.
- Failure knob `MOCK_SIDECAR_SET_POS_REFRESH_FAIL` fails a follow-up REFRESH
  (any REFRESH after an earlier `set_pos` on the same snapshot): `empty-page`,
  `no-data`, `error` (`MOCK_SIDECAR_SQLSTATE`/`MOCK_SIDECAR_MESSAGE`),
  `unexpected`, `cursor-closed`, `hang` (the bounded hold past a 1-second query
  timeout), or `transport` (the first `set_pos` succeeds, then the mock exits
  before dispatching the next request).

## Scenarios

Names follow the entrypoint without the `SQL` prefix. All are host-only SDK
conformance tests in `test-harness/tests/statement_set_pos.rs`, except the four
bulk self-change tests in `test-harness/tests/statement_bulk_operations.rs`,
with ABI counterparts in `sdk/abi-tests/tests/statement_execution.rs` and
existing-test updates in `test-harness/tests/statement_static_cursor.rs` and
`statement_diag_cursor_row_count.rs`.

### Static self-change detection

- `static_fetch_reports_own_updated_row_with_current_cells` - set-pos mode,
  static + LOCK, rowset 2: UPDATE row 2 to 42 -> status `[SUCCESS, UPDATED]`;
  fetch ABSOLUTE 1 -> `SQL_SUCCESS`, statuses `[SUCCESS, UPDATED]`, data
  `[1, 42]` (the fetch consumes the mark); fetch NEXT -> `[SUCCESS, SUCCESS]`;
  fetch ABSOLUTE 1 again -> `[SUCCESS, SUCCESS]`, data `[1, 42]`.
- `static_fetch_reports_own_deleted_row_without_writing_buffers` - rowset 2:
  DELETE row 2 -> status `[SUCCESS, DELETED]`; fetch ABSOLUTE 1 ->
  `SQL_SUCCESS`, statuses `[SUCCESS, DELETED]`, deleted row's buffer and
  indicator untouched, rows fetched 2; REFRESH of the deleted row -> `HY109`,
  status `[SUCCESS, ERROR]`, and the next fetch still reports `DELETED`;
  rowset 1 at row 2 -> `SQL_SUCCESS`, status `DELETED`, `SQLGetData` `HY109`.
- `static_fetch_own_update_cleared_by_refresh_and_delete_wins` - rowset 1:
  UPDATE 1 -> `[UPDATED]`; REFRESH 1 (no intervening fetch) -> `[SUCCESS]`;
  fetch ABSOLUTE 1 -> `[SUCCESS]`, data 11; UPDATE 1 -> `[UPDATED]`;
  DELETE 1 -> `[DELETED]`; fetch ABSOLUTE 1 -> `[DELETED]` and leaves the
  buffer untouched.
- `static_fetch_own_change_precedence_with_warning_and_error` - rowset 1:
  update `Alice` to `Alicia` (6 bytes), rebind a 4-byte `SQL_C_CHAR` buffer;
  fetch ABSOLUTE 1 -> `SQL_SUCCESS_WITH_INFO`/`01004`, status
  `SQL_ROW_SUCCESS_WITH_INFO` (warning beats UPDATED, and the mark is
  consumed); a second fetch ABSOLUTE 1 -> still
  `SQL_SUCCESS_WITH_INFO`/`01004`/status `SQL_ROW_SUCCESS_WITH_INFO`, not
  `SQL_ROW_UPDATED`. NULL-cell query: UPDATE the NULL with `SQL_NULL_DATA`,
  rebind without an indicator; fetch -> `SQL_ERROR`/`22002`, status
  `SQL_ROW_ERROR` (error beats UPDATED, and the mark is consumed); a second
  fetch -> still `SQL_ERROR`/`22002`/status `SQL_ROW_ERROR`.
- `static_extended_fetch_reports_own_updated_and_deleted_rows` - static +
  LOCK, rowset 2, `SQLExtendedFetch` FIRST: UPDATE row 2 -> status
  `[SUCCESS, UPDATED]`, ABSOLUTE 1 -> `SQL_SUCCESS`, row count 2, statuses
  `[SUCCESS, UPDATED]`, data `[1, 42]` (mark consumed); DELETE row 1 ->
  ABSOLUTE 1 -> `SQL_SUCCESS`, statuses `[DELETED, SUCCESS]`, row count 2,
  data `[777, 42]` (deleted buffer untouched, updated row current).
- `bulk_operations_update_refresh_and_delete_set_fetch_marks` (in
  `statement_bulk_operations.rs`) - bulk mode, static, variable bookmarks,
  rowset 2, fetch rows 1-2; `SQL_UPDATE_BY_BOOKMARK` row 2 -> status
  `UPDATED`; fetch ABSOLUTE 1 -> `[SUCCESS, UPDATED]` with current cells;
  fetch ABSOLUTE 1 again -> `[SUCCESS, SUCCESS]`; update row 2 then
  `SQL_FETCH_BY_BOOKMARK` row 2 without an intervening fetch -> status
  `SUCCESS`, later fetch `SUCCESS`; `SQL_DELETE_BY_BOOKMARK` row 1 ->
  later fetch `[DELETED, SUCCESS]` with row 1's buffer untouched, and the
  deleted mark persists on the next fetch.
- `set_pos_multirow_update_and_refresh_set_fetch_marks` (in
  `statement_bulk_operations.rs`) - bulk mode, static, rowset 2, fetch rows
  1-2; multirow `SQLSetPos(0, SQL_UPDATE, NO_CHANGE)` -> status
  `[UPDATED, UPDATED]`; fetch ABSOLUTE 1 -> `[UPDATED, UPDATED]` with current
  cells; fetch again -> `[SUCCESS, SUCCESS]`; update then multirow
  `SQLSetPos(0, SQL_REFRESH, NO_CHANGE)` without an intervening fetch ->
  status `[SUCCESS, SUCCESS]`, later fetch `[SUCCESS, SUCCESS]`.
- `bulk_operations_fetch_and_refresh_conversion_error_clears_updated_mark` (in
  `statement_bulk_operations.rs`) - bulk mode, static, variable bookmarks,
  rowset 2: update row 2 to `Yuri`, bind column 1 as `SQL_C_SLONG`, rowset 1;
  `SQL_FETCH_BY_BOOKMARK` row 2 -> `SQL_ERROR`/`22018`, status
  `SQL_ROW_ERROR`; rebind text, rowset 2, fetch ABSOLUTE 1 ->
  `[SUCCESS, SUCCESS]`, data `[Alice, Yuri]` (updated mark consumed);
  multirow `SQLSetPos(0, SQL_UPDATE, NO_CHANGE)` -> `[UPDATED, UPDATED]`;
  bind `SQL_C_SLONG`; multirow `SQLSetPos(0, SQL_REFRESH, NO_CHANGE)` ->
  `SQL_ERROR`/`22018`, statuses `[ERROR, ERROR]`; rebind text and fetch ->
  `[SUCCESS, SUCCESS]`, data `[Alice, Yuri]` (updated marks consumed).
- `bulk_operations_fetch_and_refresh_truncation_warning_clears_updated_mark`
  (in `statement_bulk_operations.rs`) - bulk mode, static, variable bookmarks,
  rowset 2: update row 2 to `Yuri`, bind column 1 as 4-byte `SQL_C_CHAR`,
  rowset 1; `SQL_FETCH_BY_BOOKMARK` row 2 -> `SQL_SUCCESS_WITH_INFO`/`01004`,
  status `SQL_ROW_SUCCESS_WITH_INFO`; rebind text, rowset 2, fetch ABSOLUTE 1
  -> `[SUCCESS, SUCCESS]`, data `[Alice, Yuri]`; multirow
  `SQLSetPos(0, SQL_UPDATE)` with row 1 `Alice`, row 2 `Bob` -> `[UPDATED,
  UPDATED]`; bind 4-byte `SQL_C_CHAR` for rowset 2; multirow
  `SQLSetPos(0, SQL_REFRESH)` -> `SQL_SUCCESS_WITH_INFO`/`01004`, statuses
  `[SUCCESS_WITH_INFO, SUCCESS]`; rebind text and fetch -> `[SUCCESS, SUCCESS]`,
  data `[Alice, Bob]` (updated marks consumed on warning and success rows).
- `get_info_static_cursor_bulk_bits` (updated) - pins A1, A2,
  `SQL_STATIC_SENSITIVITY`, `SQL_SCROLL_CONCURRENCY`, and `SQL_ROW_UPDATES`
  for bulk, bulk-without-set-pos, no-bookmarks, set-pos, default, and
  no-static-cursor modes (masks above).
- `statement_static_cursor` (updated default-mask assertions in
  `statement_static_cursor.rs`) - default mode A1 `0x20F`, A2 `0x2881`,
  sensitivity 0, `SQL_ROW_UPDATES` `"N"`.
- `info_crc_bits_follow_the_static_capability` (updated in
  `statement_diag_cursor_row_count.rs`) - `SQL_CA2_CRC_EXACT` is `0x2000`
  and `SQL_CA2_CRC_APPROXIMATE` is `0x4000`.

### SQLSetPos row locks

- `set_pos_exclusive_lock_and_unlock_round_trip` - set-pos mode, static +
  LOCK, rowset 2: POSITION 2 + EXCLUSIVE -> `SQL_SUCCESS`, status unchanged,
  `ROW_NUMBER` 2, `SQLGetData(1)` 2, wire `operation=1 lock_type=1`, state
  `locked=true`; repeating EXCLUSIVE is idempotent; REFRESH + NO_CHANGE keeps
  the lock; POSITION + UNLOCK -> `SQL_SUCCESS`, status unchanged, wire
  `operation=1 lock_type=2`, state `locked=false`; repeating UNLOCK is
  idempotent; close + re-execute + fetch -> REFRESH NO_CHANGE reports
  `locked=false`; POSITION + NO_CHANGE sends no request.
- `set_pos_position_with_lock_preserves_rowset_status` - static, rowset 2,
  4-byte `SQL_C_CHAR` warning fetch -> statuses `[SUCCESS_WITH_INFO, SUCCESS]`;
  POSITION 1 + EXCLUSIVE and + UNLOCK each succeed, update the mock lock
  state, and leave the status array unchanged.
- `set_pos_lock_applies_with_update_refresh_and_delete` - rowset 2:
  UPDATE 1 + EXCLUSIVE -> `UPDATED`, mock `operation=3 lock_type=1`,
  `locked=true`; REFRESH 1 + UNLOCK -> `SUCCESS`, value 11, `operation=2
  lock_type=2`, `locked=false`; UPDATE 2 + UNLOCK -> `UPDATED`,
  `locked=false`; REFRESH 2 + EXCLUSIVE -> `SUCCESS`, value 22, `locked=true`;
  DELETE 2 + EXCLUSIVE -> `DELETED`, `operation=4 lock_type=1`, state
  `locked=false deleted=true`.
- `set_pos_lock_on_deleted_or_out_of_range_row_is_hy109` - RowNumber 0 +
  POSITION + EXCLUSIVE -> `HY109`; row 3 beyond rowset 2 -> `HY107`; after
  deleting row 2, POSITION 2 + EXCLUSIVE -> `HY109`, status
  `[SUCCESS, ERROR]`, no request; fetch ABSOLUTE 6 leaves status
  `[SUCCESS, NOROW]`, POSITION 2 + EXCLUSIVE on the past-snapshot element ->
  `HY109`, status `[SUCCESS, ERROR]`, no request.
- `set_pos_position_with_lock_on_unbuffered_row_is_hy109` - set-pos mode,
  static + LOCK, rowset 600 over `many_rows`, fetch rows 1-600 (buffered page
  501-1000): POSITION 2 + EXCLUSIVE -> `SQL_ERROR`/`HY109` before any request,
  status element 2 `SQL_ROW_ERROR`, lock not applied; POSITION 501 + EXCLUSIVE
  -> `SQL_SUCCESS`, `set_pos row=501 operation=1 lock_type=1`, state
  `row=501 locked=true deleted=false`, status array otherwise unchanged,
  `ROW_NUMBER` 501.
- `set_pos_multirow_locks_are_hyc00` - bulk mode, static + LOCK, rowset 2,
  fetch: multirow `SQL_REFRESH`/`SQL_UPDATE`/`SQL_DELETE` with
  `SQL_LOCK_EXCLUSIVE` or `SQL_LOCK_UNLOCK` -> `SQL_ERROR`/`HYC00` with no
  `bulk` request and statuses/data unchanged; `SQL_REFRESH` +
  `SQL_LOCK_NO_CHANGE` succeeds and sends the request.
- `set_pos_unsupported_locks_are_hyc00` (updated) - default mode (no
  `supports_set_pos`): EXCLUSIVE and UNLOCK, including with `SQL_POSITION`,
  are `SQL_ERROR`/`HYC00` with no request.
- `set_pos_sql_add_alias_capability_and_validation_order` (updated) - in bulk
  mode (which advertises positioned updates), an exclusive lock on the
  `SQL_ADD` alias passes the lock gate and is `HY092` (SQL_ADD requires
  `SQL_LOCK_NO_CHANGE`, before the READ_ONLY concurrency check); an unknown
  lock is `HY092`.
- `set_pos_sql_add_lock_requires_no_change` - bulk mode, static + LOCK
  (`SQL_CONCUR_LOCK`), rowset 2, variable bookmarks, fetch rows 1-2:
  `SQLSetPos(0, SQL_ADD, SQL_LOCK_EXCLUSIVE)` and `SQL_LOCK_UNLOCK` ->
  `SQL_ERROR`/`HY092` with no `bulk` request and statuses/data unchanged;
  `SQLSetPos(0, SQL_ADD, SQL_LOCK_NO_CHANGE)` succeeds, statuses
  `[ADDED, ADDED]`, rows fetched 2.
- `set_pos_single_row_unchanged_in_bulk_mode` (updated) - in bulk mode,
  REFRESH + EXCLUSIVE succeeds, status `[SUCCESS, SUCCESS]`, mock state
  `row=1 locked=true deleted=false`.

### SQLSetPos cross-page UPDATE follow-up REFRESH failures

All seven use static + LOCK, query `select n from many_rows`, rowset 600,
`SQLFetchScroll(NEXT)` (rows 1-600), set element 1 to 42, call
`SQLSetPos(2, SQL_UPDATE, SQL_NO_CHANGE)`; each asserts `SQL_ERROR`,
status `[SUCCESS, ERROR, ...]`, the first wire request
`set_pos row=2 operation=3 lock_type=0`, and the follow-up request where the
transport survives.

- `set_pos_cross_page_update_follow_up_empty_page_is_hy000` - knob
  `empty-page` -> `HY000`.
- `set_pos_cross_page_update_follow_up_no_data_is_hy109` - knob `no-data` ->
  `HY109`.
- `set_pos_cross_page_update_follow_up_error_maps_sqlstate` - knob `error`,
  sidecar SQLSTATE `40001` -> `SQL_ERROR`/`40001`.
- `set_pos_cross_page_update_follow_up_unexpected_reply_is_hy000` - knob
  `unexpected` -> `HY000`.
- `set_pos_cross_page_update_follow_up_cursor_closed_is_hy010` - knob
  `cursor-closed` -> `HY010`.
- `set_pos_cross_page_update_follow_up_transport_is_08s01` - knob `transport`
  -> `08S01` and the mock process has exited.
- `set_pos_cross_page_update_follow_up_timeout_is_hyt00` - knob `hang` with
  `SQL_ATTR_QUERY_TIMEOUT` 1 -> `HYT00` within 10 seconds.

### ABI counterparts (`statement_execution.rs`)

- `get_info_static_cursor_capabilities_through_the_dll` - default, set-pos,
  bulk, and no-static-cursor modes: `SQLGetInfo` A1/A2, sensitivity,
  `SQL_ROW_UPDATES`, and scroll concurrency through the DLL match the masks
  above.
- `set_pos_lock_and_static_self_update_through_the_dll` - UPDATE 2 marks row 2
  updated; the fetch writes `[1, 42]` and reports `[SUCCESS, UPDATED]`
  (consuming the mark); POSITION + EXCLUSIVE/UNLOCK cross the wire and leave
  the statuses `[SUCCESS, UPDATED]`; DELETE 1 writes `[DELETED, UPDATED]`
  (element 2 stale from the fetch); the next fetch reports
  `[DELETED, SUCCESS]` with row 1's buffer untouched; unknown lock 99 ->
  `HY092`.
- `set_pos_lock_without_capability_is_hyc00_through_the_dll` - default mode:
  POSITION + EXCLUSIVE and + UNLOCK -> `HYC00`; POSITION + NO_CHANGE succeeds
  and sends no `set_pos`.
- `set_pos_multirow_locks_are_hyc00_through_the_dll` - bulk mode: multirow
  REFRESH/UPDATE/DELETE with EXCLUSIVE/UNLOCK -> `HYC00` and no `bulk`
  request; REFRESH + NO_CHANGE succeeds.
- `set_pos_position_with_lock_on_unbuffered_row_is_hy109_through_the_dll` -
  rowset 600 over `many_rows`, fetch NEXT: POSITION 2 + EXCLUSIVE -> `HY109`,
  status element `SQL_ROW_ERROR`, no `set_pos` request; POSITION 501 +
  EXCLUSIVE succeeds and reports `set_pos_state row=501 locked=true
  deleted=false`.
- `set_pos_cross_page_follow_up_empty_page_is_hy000_through_the_dll`,
  `_no_data_is_hy109`, `_error_is_mapped`, `_unexpected_reply_is_hy000`,
  `_cursor_closed_is_hy010`, `_transport_is_08s01`, `_timeout_is_hyt00` - the
  seven follow-up failure branches through the DLL, each with status
  `SQL_ROW_ERROR` on the target element and the branch's SQLSTATE.

## Expected outcomes

| Scenario | Expected outcome (flex) |
| --- | --- |
| `static_fetch_reports_own_updated_row_with_current_cells` | fetch `SQL_SUCCESS`; statuses `[SUCCESS, UPDATED]`; data `[1, 42]`; later fetch `[SUCCESS, SUCCESS]` (mark consumed) |
| `static_fetch_reports_own_deleted_row_without_writing_buffers` | fetch `SQL_SUCCESS`; statuses `[SUCCESS, DELETED]`; deleted buffer/indicator untouched; rows fetched 2; REFRESH `HY109`/status ERROR; next fetch `DELETED`; `SQLGetData` `HY109` |
| `static_fetch_own_update_cleared_by_refresh_and_delete_wins` | REFRESH (no fetch) clears UPDATED -> SUCCESS, fetch `SUCCESS` data 11; DELETE after UPDATE reports DELETED, buffer untouched |
| `static_fetch_own_change_precedence_with_warning_and_error` | truncation `SQL_SUCCESS_WITH_INFO`/`01004`/status `SUCCESS_WITH_INFO`, second fetch same; error `SQL_ERROR`/`22002`/status `ERROR`, second fetch same |
| `static_extended_fetch_reports_own_updated_and_deleted_rows` | `SQLExtendedFetch` `SQL_SUCCESS`; row count 2; statuses `[SUCCESS, UPDATED]` then `[DELETED, SUCCESS]`; data `[1, 42]` then `[777, 42]` |
| `bulk_operations_update_refresh_and_delete_set_fetch_marks` | bulk update marks UPDATED; fetch `[SUCCESS, UPDATED]` then `[SUCCESS, SUCCESS]`; bulk refresh clears without fetch (`SUCCESS`, later fetch `SUCCESS`); bulk delete -> fetch `[DELETED, SUCCESS]`, row 1 buffer untouched, mark persists |
| `set_pos_multirow_update_and_refresh_set_fetch_marks` | multirow UPDATE `[UPDATED, UPDATED]`; fetch `[UPDATED, UPDATED]` then `[SUCCESS, SUCCESS]`; multirow REFRESH (no fetch) clears -> `[SUCCESS, SUCCESS]`, later fetch `SUCCESS` |
| `bulk_operations_fetch_and_refresh_conversion_error_clears_updated_mark` | bulk fetch/refresh conversion error -> `SQL_ERROR`/`22018`, status `ERROR`; next fetch `[SUCCESS, SUCCESS]` with current cells (updated marks consumed) |
| `bulk_operations_fetch_and_refresh_truncation_warning_clears_updated_mark` | bulk fetch/refresh truncation `SQL_SUCCESS_WITH_INFO`/`01004`, status `SUCCESS_WITH_INFO` then `SUCCESS`; next fetch `[SUCCESS, SUCCESS]` (updated marks consumed) |
| `get_info_static_cursor_bulk_bits` | exact A1/A2/sensitivity/concurrency/`ROW_UPDATES` per mode: bulk `0xF1FCF`/`0x28E3`/6/3/"Y"; bulk-no-pos `0x8020F`/`0x2881`/0/1/"N"; no-bookmarks `0x207`/`0x2881`/0/1/"N"; set-pos `0x1FCF`/`0x28E3`/6/3/"Y"; default `0x20F`/`0x2881`/0/1/"N"; no-static 0/0/0/1/"N" |
| `statement_static_cursor` (default masks) | A1 `0x20F`, A2 `0x2881`, sensitivity 0, `ROW_UPDATES` `"N"` |
| `info_crc_bits_follow_the_static_capability` | `SQL_CA2_CRC_EXACT` `0x2000`, `SQL_CA2_CRC_APPROXIMATE` `0x4000` |
| `set_pos_exclusive_lock_and_unlock_round_trip` | POSITION + lock crosses wire, statuses unchanged, lock state round-trips and resets on new snapshot; POSITION NO_CHANGE sends nothing |
| `set_pos_position_with_lock_preserves_rowset_status` | POSITION + EXCLUSIVE/UNLOCK `SQL_SUCCESS`, statuses unchanged, mock lock state changes |
| `set_pos_lock_applies_with_update_refresh_and_delete` | lock/unlock applies after UPDATE/REFRESH/DELETE; DELETE clears lock; states as recorded |
| `set_pos_lock_on_deleted_or_out_of_range_row_is_hy109` | zero/deleted/past-snapshot `HY109` status ERROR, no wire request; past-rowset `HY107` |
| `set_pos_position_with_lock_on_unbuffered_row_is_hy109` | unbuffered POSITION + EXCLUSIVE `HY109`, status element ERROR, no `set_pos` request; buffered 501 succeeds, lock applied |
| `set_pos_multirow_locks_are_hyc00` | multirow EXCLUSIVE/UNLOCK `HYC00` no `bulk` request, statuses/data unchanged; NO_CHANGE succeeds |
| `set_pos_unsupported_locks_are_hyc00` | default mode EXCLUSIVE/UNLOCK (including POSITION) `SQL_ERROR`/`HYC00`; no request |
| `set_pos_sql_add_alias_capability_and_validation_order` | bulk mode EXCLUSIVE on `SQL_ADD` -> `HY092` (SQL_ADD requires NO_CHANGE, before READ_ONLY); unknown lock `HY092` |
| `set_pos_sql_add_lock_requires_no_change` | bulk mode EXCLUSIVE/UNLOCK on `SQL_ADD` -> `HY092`, no `bulk` request; NO_CHANGE succeeds `[ADDED, ADDED]` |
| `set_pos_single_row_unchanged_in_bulk_mode` | bulk mode REFRESH + EXCLUSIVE `SQL_SUCCESS`, statuses `[SUCCESS, SUCCESS]`, locked=true |
| `set_pos_cross_page_update_follow_up_empty_page_is_hy000` | `SQL_ERROR`/`HY000`; status element ERROR |
| `set_pos_cross_page_update_follow_up_no_data_is_hy109` | `SQL_ERROR`/`HY109`; status element ERROR |
| `set_pos_cross_page_update_follow_up_error_maps_sqlstate` | `SQL_ERROR`/`40001`; status element ERROR |
| `set_pos_cross_page_update_follow_up_unexpected_reply_is_hy000` | `SQL_ERROR`/`HY000`; status element ERROR |
| `set_pos_cross_page_update_follow_up_cursor_closed_is_hy010` | `SQL_ERROR`/`HY010`; status element ERROR |
| `set_pos_cross_page_update_follow_up_transport_is_08s01` | `SQL_ERROR`/`08S01`; sidecar exited; status element ERROR |
| `set_pos_cross_page_update_follow_up_timeout_is_hyt00` | `SQL_ERROR`/`HYT00`; under 10 s; status element ERROR |
| `get_info_static_cursor_capabilities_through_the_dll` | same masks through `SQLGetInfo` for default/set-pos/bulk/no-static |
| `set_pos_lock_and_static_self_update_through_the_dll` | UPDATE/fetch statuses and data (`[SUCCESS, UPDATED]` consumed); POSITION lock round-trip leaves `[SUCCESS, UPDATED]`; DELETE 1 -> `[DELETED, UPDATED]`; next fetch `[DELETED, SUCCESS]`; lock 99 `HY092` |
| `set_pos_lock_without_capability_is_hyc00_through_the_dll` | POSITION + EXCLUSIVE/UNLOCK `HYC00`; POSITION NO_CHANGE no `set_pos` |
| `set_pos_multirow_locks_are_hyc00_through_the_dll` | multirow EXCLUSIVE/UNLOCK `HYC00`, no `bulk` request; NO_CHANGE succeeds |
| `set_pos_position_with_lock_on_unbuffered_row_is_hy109_through_the_dll` | unbuffered POSITION + EXCLUSIVE `HY109`/status ERROR/no request; buffered 501 locks |
| `set_pos_cross_page_follow_up_*_through_the_dll` | each branch's SQLSTATE, status `SQL_ROW_ERROR`, target row error only |

## Replay plan

- **Classification:** every scenario is host-only and has no
  `ScenarioDefinition`, so it carries no `replay`/`portability` field, is not
  in `REQUIRED_SCENARIOS`, and adds no `function-baselines.json` entry and no
  `PENDING_REPLAY` entry. Were it classified as a baseline scenario, each would
  be `replay: "flex"` / `portability: "portable"` (driver behavior, no server
  syntax or server message text). The existing SQL Server capture for
  `SQLGetInfo` cursor values stays the documented deviation; no scenario here
  replays against that capture.
- **`DriverApi` methods needed:** none. These are direct-FFI SDK conformance
  tests (`flex_odbc_test_harness::*`) and ABI tests through `flex_odbc.dll`.
- **Replay test location and filter:** `cargo test target statement_set_pos`
  (`--test-threads=1`), the ABI target `statement_execution` (filter
  `through_the_dll`), and the existing `statement_static_cursor` /
  `statement_diag_cursor_row_count` targets. The new mock knob lives in
  `test-harness/src/bin/mock_sidecar/mod.rs`.
- **`PENDING_REPLAY` entries added or removed:** none.
- **Assertions:** direct conformance assertions; `step_matches` does not apply.
- **Per-scenario outcome (round 3 revision):** the updated-mark-consumed
  assertions in `static_fetch_reports_own_updated_row_with_current_cells`,
  `static_extended_fetch_reports_own_updated_and_deleted_rows`, the two bulk
  self-change tests' second fetch, and the final fetch in
  `set_pos_lock_and_static_self_update_through_the_dll` are **red until the
  host consumes the updated mark on the reporting fetch**; the same applies to
  `set_pos_multirow_locks_are_hyc00` (and its ABI counterpart),
  `set_pos_sql_add_lock_requires_no_change`, and
  `set_pos_position_with_lock_on_unbuffered_row_is_hy109` (and its ABI
  counterpart), which are **red until their host rules land**.
  `static_fetch_reports_own_deleted_row_without_writing_buffers` (deleted-mark
  persistence), `static_fetch_own_update_cleared_by_refresh_and_delete_wins`
  (REFRESH clearing without a fetch, DELETE winning), and
  `static_fetch_own_change_precedence_with_warning_and_error` (warning/error
  precedence and second fetch) are **green now**; the bulk mark/refresh/delete
  paths and multirow refresh clearing in the two bulk tests are green once
  the shared fetch-consumption rule lands. The seven Part 3 host-local
  failure-branch scenarios and the seven ABI failure-branch scenarios are
  **green now**. All other Part 1 self-change scenarios, Part 2 lock
  scenarios, the updated `get_info_static_cursor_bulk_bits`, and the ABI
  capabilities/lock tests are **red until this task's host implementation
  lands**, then expected green. The existing updated expectations in
  `statement_static_cursor.rs` and `statement_diag_cursor_row_count.rs` are
  red until the standard constants land. The round 3 tests
  `bulk_operations_fetch_and_refresh_conversion_error_clears_updated_mark` and
  `bulk_operations_fetch_and_refresh_truncation_warning_clears_updated_mark`
  (the bulk FetchByBookmark/RefreshRows conversion error and warning branches
  clearing the updated mark) are **green now**; the round 2 host fix clears
  the mark on both outcomes. No scenario is `PENDING_REPLAY`.

## Deferred entries closed by this task

- `DEF-2026-12-07-static-cursors-do-not-detect-their-own-c` — closed by the
  self-change tracking and `SQLGetInfo` sensitivity/`SQL_ROW_UPDATES` pins.
- `DEF-2026-12-08-sqlgetinfo-cursor-values-are-sql-server` — closed for the
  host: the standard capability-gated values replace the SQL Server capture
  (the capture stays a documented deviation; no baseline edit).
- `DEF-2026-12-22-sqlgetinfo-ca1-bit-values` — closed by the standard CA1/CA2
  constants and the exact mask tests.
- `DEF-2026-12-22-sqlsetpos-follow-up-refresh-failure-tests` — closed by the
  mock failure knob and the host-local + ABI failure-branch tests.

The architect/coder move these four entries from `docs/archive/deferred/open.md` to
`docs/archive/deferred/archive/2026-12.md` (state `resolved (static-cursor-self-update-detection)`)
in the implementation commit; the tester does not edit the deferred log.

## ADR / rule follow-ups (operator action)

- **ADR 0010 section 8 / ADR 0041 section 7.** The SQLGetInfo static cursor
  masks now use the standard `um/sqlext.h` values and advertise
  `SQL_CA1_LOCK_EXCLUSIVE`/`SQL_CA1_LOCK_UNLOCK`,
  `SQL_CA2_SENSITIVITY_UPDATES`/`DELETIONS`, `SQL_STATIC_SENSITIVITY = 0x6`,
  and `SQL_ROW_UPDATES = "Y"` when static + positioned updates are available.
  The ADR text still names the older non-standard constants and says static
  own-change statuses are deferred; the architect records the amendment.
- **Rules drafts.** The lane cannot edit `.claude/`. Drafts for the operator:
  `docs/archive/agent-changes/static-cursor-self-update-detection-rules.md`
  (`wire-protocol.md`: `SQL_POSITION` crosses the wire when it carries a
  non-`NO_CHANGE` lock; `odbc-behavior.md`: SQLSetPos lock acceptance,
  standard GetInfo masks, and static own-change fetch statuses).

## Conflicts / pending

- **SQL Server capture deviation.** SQL Server's `SQL_STATIC_CURSOR_ATTRIBUTES1`
  `0x8124F`, `SQL_STATIC_CURSOR_ATTRIBUTES2`, `SQL_STATIC_SENSITIVITY`, and
  `SQL_ROW_UPDATES` values are not flex's capability-gated values; the existing
  capture remains the documented deviation (`DEF-2026-12-08`). No baseline
  scenario is added or edited.
- **Reference-silent details.** The exact row-lock lifetime is driver-defined
  (flex scopes it to the static snapshot and clears it on cursor close); the
  lock applies after the operation; repeating EXCLUSIVE/UNLOCK is idempotent.
  A lock failure is mapped through the sidecar's `42000`; the mock does not
  simulate a failure. `SQL_ROW_ADDED` at fetch time is not produced because
  inserted rows do not join the snapshot (ADR 0040); `SQL_CA2_SENSITIVITY_ADDITIONS`
  and `SQL_SS_ADDITIONS` stay clear.
