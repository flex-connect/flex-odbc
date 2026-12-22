# SQLSetPos (Phase 9)

This spec covers the `SQLSetPos` entrypoint for the four single-row operations
`SQL_POSITION`, `SQL_REFRESH`, `SQL_UPDATE`, and `SQL_DELETE` on an open static
snapshot, as frozen by ADR 0010 decision 13. It is **reference-derived with no
SQL Server capture**: every scenario is a host-only SDK conformance test and
there is no `ScenarioDefinition`, no `REQUIRED_SCENARIOS` name, and no
`test-data/expected` entry. Do not add a `tools/sqlserver-baseline` scenario for
anything below.

Scope: the validation order, the row status transitions, the capability gate
(`supports_set_pos`), the concurrency rules that make update/delete reachable,
the `HY090`/`21S02` update-value rules, and the export / `SQLGetFunctions`
surface. Out of scope (ADR decision 13 "Deferred"): `SQL_ADD` and
`SQLBulkOperations`, the multirow form (`RowNumber = 0`) with the row-operation
array, data-at-execution columns (`SQLPutData` per column), optimistic
concurrency, and positioning on a forward-only cursor.

## Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetpos-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetstmtattr-function?view=sql-server-ver17

## Reference digest

Verbatim from the pages above (fetched 2026-12-12). The page names the third
argument *Operation* (the task brief calls it `fOption`) and the fourth
*LockType* (the brief calls it `fLock`).

### Syntax

```cpp
SQLRETURN SQLSetPos(
     SQLHSTMT        StatementHandle,
     SQLSETPOSIROW   RowNumber,
     SQLUSMALLINT    Operation,
     SQLUSMALLINT    LockType);
```

### Returns

> SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_NEED\_DATA,
> SQL\_STILL\_EXECUTING, SQL\_ERROR, or SQL\_INVALID\_HANDLE.

### SQLSTATE (rows relied on, verbatim)

> | SQLSTATE | Error | Description |
> | --- | --- | --- |
> | 01000 | General warning | Driver-specific informational message. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
> | 01001 | Cursor operation conflict | The *Operation* argument was SQL\_DELETE or SQL\_UPDATE, and no rows or more than one row were deleted or updated. ... (Function returns SQL\_SUCCESS\_WITH\_INFO.) The *Operation* argument was SQL\_DELETE or SQL\_UPDATE, and the operation failed because of optimistic concurrency. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
> | 01004 | String data right truncation | The *Operation* argument was SQL\_REFRESH, and string or binary data returned for a column or columns with a data type of SQL\_C\_CHAR or SQL\_C\_BINARY resulted in the truncation of nonblank character or non-NULL binary data. |
> | 01S01 | Error in row | The *RowNumber* argument was 0, and an error occurred in one or more rows while performing the operation specified with the *Operation* argument. ... (This SQLSTATE is returned only when **SQLSetPos** is called after **SQLExtendedFetch**, if the driver is an ODBC *2.x* driver and the cursor library is not used.) |
> | 01S07 | Fractional truncation | The *Operation* argument was SQL\_REFRESH, the data type of the application buffer was not SQL\_C\_CHAR or SQL\_C\_BINARY, and the data returned to application buffers for one or more columns was truncated. ... (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
> | 07006 | Restricted data type attribute violation | The data value of a column in the result set could not be converted to the data type specified by *TargetType* in the call to **SQLBindCol**. |
> | 07009 | Invalid descriptor index | The argument *Operation* was SQL\_REFRESH or SQL\_UPDATE, and a column was bound with a column number greater than the number of columns in the result set. |
> | 21S02 | Degree of derived table does not match column list | The argument *Operation* was SQL\_UPDATE, and no columns were updatable because all columns were either unbound, read-only, or the value in the bound length/indicator buffer was SQL\_COLUMN\_IGNORE. |
> | 22001 | String data, right truncation | The *Operation* argument was SQL\_UPDATE, and the assignment of a character or binary value to a column resulted in the truncation of nonblank (for characters) or non-null (for binary) characters or bytes. |
> | 22003 | Numeric value out of range | The argument *Operation* was SQL\_UPDATE, and the assignment of a numeric value to a column in the result set caused the whole (as opposed to fractional) part of the number to be truncated. ... |
> | 24000 | Invalid cursor state | The *StatementHandle* was in an executed state, but no result set was associated with the *StatementHandle*. (DM) A cursor was open on the *StatementHandle*, but **SQLFetch** or **SQLFetchScroll** had not been called. A cursor was open on the *StatementHandle*, and **SQLFetch** or **SQLFetchScroll** had been called, but the cursor was positioned before the start of the result set or after the end of the result set. The argument *Operation* was SQL\_DELETE, SQL\_REFRESH, or SQL\_UPDATE, and the cursor was positioned before the start of the result set or after the end of the result set. |
> | HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. ... |
> | HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
> | HY008 | Operation canceled | Asynchronous processing was enabled for the *StatementHandle*. ... |
> | HY010 | Function sequence error | (DM) ... (DM) The specified *StatementHandle* was not in an executed state. The function was called without first calling **SQLExecDirect**, **SQLExecute**, or a catalog function. ... |
> | HY011 | Attribute cannot be set now | (DM) The driver was an ODBC *2.x* driver; the SQL\_ATTR\_ROW\_STATUS\_PTR statement attribute was set; then **SQLSetPos** was called before **SQLFetch**, **SQLFetchScroll**, or **SQLExtendedFetch** was called. |
> | HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
> | HY090 | Invalid string or buffer length | The *Operation* argument was SQL\_UPDATE, a data value was a null pointer, and the column length value was not 0, SQL\_DATA\_AT\_EXEC, SQL\_COLUMN\_IGNORE, SQL\_NULL\_DATA, or less than or equal to SQL\_LEN\_DATA\_AT\_EXEC\_OFFSET. The *Operation* argument was SQL\_UPDATE; a data value was not a null pointer; the C data type was SQL\_C\_BINARY or SQL\_C\_CHAR; and the column length value was less than 0 but not equal to SQL\_DATA\_AT\_EXEC, SQL\_COLUMN\_IGNORE, SQL\_NTS, or SQL\_NULL\_DATA, or less than or equal to SQL\_LEN\_DATA\_AT\_EXEC\_OFFSET. ... |
> | HY092 | Invalid attribute identifier | (DM) The value specified for the *Operation* argument was invalid. (DM) The value specified for the *LockType* argument was invalid. The *Operation* argument was SQL\_UPDATE or SQL\_DELETE, and the SQL\_ATTR\_CONCURRENCY statement attribute was SQL\_ATTR\_CONCUR\_READ\_ONLY. |
> | HY107 | Row value out of range | The value specified for the argument *RowNumber* was greater than the number of rows in the rowset. |
> | HY109 | Invalid cursor position | The cursor associated with the *StatementHandle* was defined as forward-only, so the cursor could not be positioned within the rowset. ... The *Operation* argument was SQL\_UPDATE, SQL\_DELETE, or SQL\_REFRESH, and the row identified by the *RowNumber* argument had been deleted or had not been fetched. (DM) The *RowNumber* argument was 0, and the *Operation* argument was SQL\_POSITION. ... |
> | HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) ... |
> | HYC00 | Optional feature not implemented | The driver or data source does not support the operation requested in the *Operation* argument or the *LockType* argument. |
> | HYT00 | Timeout expired | The query timeout period expired before the data source returned the result set. ... |
> | HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. ... |
> | IM001 | Driver does not support this function | (DM) The driver associated with the *StatementHandle* does not support the function. |
> | IM017 | Polling is disabled in asynchronous notification mode | Whenever the notification model is used, polling is disabled. |
> | IM018 | **SQLCompleteAsync** has not been called to complete the previous asynchronous operation on this handle. | ... |

### RowNumber argument rules (verbatim)

> The *RowNumber* argument specifies the number of the row in the rowset on
> which to perform the operation specified by the *Operation* argument. If
> *RowNumber* is 0, the operation applies to every row in the rowset.
> *RowNumber* must be a value from 0 to the number of rows in the rowset.
>
> Note
>
> In the C language, arrays are 0-based and the *RowNumber* argument is 1-based.
> ...
>
> All operations position the cursor on the row specified by *RowNumber*.

### Operation (fOption) argument rules (verbatim)

> | *Operation*argument | Operation |
> | --- | --- |
> | SQL\_POSITION | The driver positions the cursor on the row specified by *RowNumber*. The contents of the row status array pointed to by the SQL\_ATTR\_ROW\_OPERATION\_PTR statement attribute are ignored for the SQL\_POSITION *Operation*. |
> | SQL\_REFRESH | The driver positions the cursor on the row specified by *RowNumber* and refreshes data in the rowset buffers for that row. ... A successful refresh with **SQLSetPos** will not change a row status of SQL\_ROW\_DELETED. ... A successful refresh with **SQLSetPos** will change a row status of SQL\_ROW\_ADDED to SQL\_ROW\_SUCCESS (if the row status array exists). A successful refresh with **SQLSetPos** will change a row status of SQL\_ROW\_UPDATED to the row's new status (if the row status array exists). If an error occurs in a **SQLSetPos** operation on a row, the row status is set to SQL\_ROW\_ERROR (if the row status array exists). ... |
> | SQL\_UPDATE | The driver positions the cursor on the row specified by *RowNumber* and updates the underlying row of data with the values in the rowset buffers (the *TargetValuePtr* argument in **SQLBindCol**). It retrieves the lengths of the data from the length/indicator buffers (the *StrLen\_or\_IndPtr* argument in **SQLBindCol**). If the length of any column is SQL\_COLUMN\_IGNORE, the column is not updated. After updating the row, the driver changes the corresponding element of the row status array to SQL\_ROW\_UPDATED or SQL\_ROW\_SUCCESS\_WITH\_INFO (if the row status array exists). ... |
> | SQL\_DELETE | The driver positions the cursor on the row specified by *RowNumber* and deletes the underlying row of data. It changes the corresponding element of the row status array to SQL\_ROW\_DELETED. After the row has been deleted, the following are not valid for the row: positioned update and delete statements, calls to **SQLGetData**, and calls to **SQLSetPos** with *Operation* set to anything except SQL\_POSITION. ... |

Deprecation note (verbatim):

> The SQL\_ADD value for the *Operation* argument has been deprecated for ODBC
> *3.x*. ODBC *3.x* drivers will need to support SQL\_ADD for backward
> compatibility. This functionality has been replaced by a call to
> **SQLBulkOperations** with an *Operation* of SQL\_ADD. ...

### LockType (fLock) argument rules (verbatim)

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

Concurrency use (verbatim):

> - If the application sets *LockType* to SQL\_LOCK\_NO\_CHANGE, the driver
>   guarantees that an update or delete operation will succeed only if the
>   application specified SQL\_CONCUR\_LOCK for the SQL\_ATTR\_CONCURRENCY
>   statement attribute.
> - If the application specifies SQL\_CONCUR\_ROWVER or SQL\_CONCUR\_VALUES for
>   the SQL\_ATTR\_CONCURRENCY statement attribute, the driver compares row
>   versions or values and rejects the operation if the row has changed since
>   the application fetched the row.
> - If the application specifies SQL\_CONCUR\_READ\_ONLY for the
>   SQL\_ATTR\_CONCURRENCY statement attribute, the driver rejects any update
>   or delete operation.

### Status array rules (verbatim)

> The row status array (as pointed to by the SQL\_DESC\_ARRAY\_STATUS\_PTR field
> in the IRD and the SQL\_ATTR\_ROW\_STATUS\_ARRAY statement attribute) contains
> status values for each row of data in the rowset. The driver sets the status
> values in this array after a call to **SQLFetch**, **SQLFetchScroll**,
> **SQLBulkOperations**, or **SQLSetPos**. ...
>
> If an error occurs that pertains to a single row, the driver:
>
> - Sets the element for the row in the row status array pointed to by the
>   SQL\_ATTR\_ROW\_STATUS\_PTR statement attribute to SQL\_ROW\_ERROR.
> - Posts one or more additional SQLSTATEs for the error in the error queue and
>   sets the SQL\_DIAG\_ROW\_NUMBER field in the diagnostic data structure.

`SQLSetPos` with `SQL_POSITION` and `RowNumber = 0` (verbatim):

> **SQLSetPos** with an *Operation* of SQL\_POSITION and a *RowNumber* equal to
> 0 will return SQLSTATE HY109 (Invalid cursor position).

### SQLSetStmtAttr `SQL_ATTR_CONCURRENCY` digest (verbatim)

Attribute rule:

> **SQL\_ATTR\_CONCURRENCY** (ODBC 2.0) An SQLULEN value that specifies the
> cursor concurrency: SQL\_CONCUR\_READ\_ONLY = Cursor is read-only. No updates
> are allowed. SQL\_CONCUR\_LOCK = Cursor uses the lowest level of locking
> sufficient to ensure that the row can be updated. SQL\_CONCUR\_ROWVER =
> Cursor uses optimistic concurrency control, comparing row versions ...
> SQL\_CONCUR\_VALUES = Cursor uses optimistic concurrency control, comparing
> values. The default value for SQL\_ATTR\_CONCURRENCY is
> SQL\_CONCUR\_READ\_ONLY. This attribute cannot be specified for an open
> cursor. ... If the specified concurrency is not supported by the data source,
> the driver substitutes a different concurrency and returns SQLSTATE 01S02
> (Option value changed). For SQL\_CONCUR\_VALUES, the driver substitutes
> SQL\_CONCUR\_ROWVER, and vice versa. For SQL\_CONCUR\_LOCK, the driver
> substitutes, in order, SQL\_CONCUR\_ROWVER or SQL\_CONCUR\_VALUES.

SQLSTATE row used here:

> | 01S02 | Option value changed | The driver did not support the value specified in *ValuePtr*, or the value specified in *ValuePtr* was invalid because of implementation working conditions, so the driver substituted a similar value. (**SQLGetStmtAttr** can be called to determine the temporarily substituted value.) The substitute value is valid for the *StatementHandle* until the cursor is closed, at which point the statement attribute reverts to its previous value. The statement attributes that can be changed are: SQL\_ATTR\_CONCURRENCY ... (Function returns SQL\_SUCCESS\_WITH\_INFO.) |

## Design in force (ADR 0010 decision 13)

Capability: the hello exchange gains `supports_set_pos` (field 11) on
`HelloRequest` and `HelloResponse`. `SQLSetPos` is exported and reported by
`SQLGetFunctions` (`SQL_API_SQLSETPOS = 68`) regardless of the capability.

Validation order (the reference leaves precedence open; the host fixes it):

1. statement not executed with an open cursor — `HY010`;
2. invalid `Operation`, or unknown `LockType` — `HY092`; `SQL_ADD` — `HYC00`;
   `SQL_LOCK_EXCLUSIVE` / `SQL_LOCK_UNLOCK` — `HYC00`;
3. no rowset positioned (before the start or past the end) — `24000`;
4. forward-only cursor — `HY109`;
5. `RowNumber = 0`: `SQL_POSITION` — `HY109`; multirow
   `SQL_REFRESH`/`SQL_UPDATE`/`SQL_DELETE` — `HYC00`;
6. `RowNumber` greater than the rowset size — `HY107`;
7. the target row status is `SQL_ROW_NOROW`/`SQL_ROW_DELETED` for
   REFRESH/UPDATE/DELETE — `HY109`, and the element becomes `SQL_ROW_ERROR`;
8. UPDATE/DELETE on effective `SQL_CONCUR_READ_ONLY` — `HY092`;
9. REFRESH/UPDATE/DELETE without `supports_set_pos` — `HYC00`;
10. UPDATE value rules: `SQL_NULL_DATA` sends a null cell, `SQL_COLUMN_IGNORE`
    omits the column, an invalid negative length or a null data pointer with a
    nonzero length is `HY090`, a data-at-execution length is `HYC00`; no
    updatable column is `21S02`.

Concurrency: READ_ONLY stays the default. With `supports_set_pos` a static
cursor accepts `SQL_CONCUR_LOCK`; a requested VALUES/ROWVER substitutes LOCK
with `01S02`; without the capability any non-READ_ONLY request substitutes
READ_ONLY with `01S02`.

Status array: POSITION leaves the element unchanged; REFRESH sets
`SQL_ROW_SUCCESS`; UPDATE sets `SQL_ROW_UPDATED`; DELETE sets
`SQL_ROW_DELETED`; a failed operation sets `SQL_ROW_ERROR`. A null status
pointer is not an error. The reference's "successful refresh ... will not
change a row status of SQL_ROW_DELETED" is why REFRESH on a deleted row is a
failure (`HY109`) rather than a preserved status.

Positioning: every operation positions the cursor on `RowNumber` (ADR 0010
decision 13). `SQL_UPDATE` positions the cursor on the target row and refreshes
that row's buffered values from the updated row (reading the bound buffers at
`RowNumber`'s rowset element), so a following `SQLGetData` reads the new value
without an intervening `SQL_REFRESH` and `SQL_ATTR_ROW_NUMBER` reports the
target row. `SQL_DELETE` positions the cursor on the deleted row, so
`SQL_ATTR_ROW_NUMBER` and a following `SQLGetData` are `SQL_ERROR`/`HY109`
(ADR 0010 decision 15; the deleted row is not readable, not even the previously
current row). The fix scenarios below are frozen in
`docs/test-specs/phase-9/sqlsetpos-positioning.md`.

Wire: `Request.set_pos = 42` carries `SetPosRequest { connection_id,
statement_id, row_number (1-based absolute row), operation, lock_type,
repeated SetPosValue }`; `SetPosValue { column, value: Cell }`. `SQL_POSITION`
never crosses the wire. The reply is `OperationResponse`: a REFRESH reply
carries a one-row `Page`; UPDATE/DELETE carry `affected_rows = 1`. The sidecar
mutates its snapshot in place; a deleted row is tombstoned so a later REFRESH
of it is `HY109`.

## Required implementation (coder)

Export / ABI:

- `SQLSetPos` (ANSI only; no wide form is defined) exported from
  `sdk/src/odbc/ffi/` with signature `(SQLHSTMT, SQLSETPOSIROW, SQLUSMALLINT,
  SQLUSMALLINT)`. Append the exact line `SQLSetPos` to the end of
  `sdk/abi-tests/exported-symbols.txt` (the list is append-ordered; its current
  tail is `SQLSetStmtAttr`, `SQLSetStmtAttrW`, `SQLGetStmtAttr`,
  `SQLGetStmtAttrW`, `SQLSetConnectAttr`, `SQLGetConnectAttrW`). The export list held 91 symbols before this slice, so
  the addition makes 92 (30 wide); the architect has already moved the stated
  counts to 92 in `docs/odbc-support.md` line 4, `docs/conformance-matrix.md`
  line 1, and `README.md` line 20, and `scripts/check-docs-export-surface.ps1`
  checks them. The conformance-matrix `SQLSetPos` row
  and the `docs/odbc-support.md` "Supported" row already exist.
- `sdk/src/odbc/functions.rs`: change `SQL_API_SQLSETPOS = 68` from
  unsupported (`false`) to supported (`true`).
- Constants to add to `sdk/src/odbc/mod.rs` (values from the Windows SDK
  `sqlext.h`; `SQLSETPOSIROW` is `SQLULEN` (`UINT64` on `_WIN64`) — this spec
  supersedes the earlier `SQLUSMALLINT` parenthetical):
  `SQL_POSITION` 0, `SQL_REFRESH` 1, `SQL_UPDATE` 2, `SQL_DELETE` 3,
  `SQL_ADD` 4; `SQL_LOCK_NO_CHANGE` 0, `SQL_LOCK_EXCLUSIVE` 1,
  `SQL_LOCK_UNLOCK` 2; `SQL_ROW_DELETED` 1, `SQL_ROW_UPDATED` 2,
  `SQL_ROW_ADDED` 4; `SQL_COLUMN_IGNORE` (use the `sqlext.h` value verbatim;
  it was not readable in this environment). `SQL_ROW_SUCCESS`, `SQL_ROW_ERROR`,
  `SQL_ROW_NOROW`, and `SQL_CONCUR_LOCK` already exist.
- `SQLGetInfo` cursor masks, with `supports_set_pos`: `SQL_STATIC_CURSOR_
  ATTRIBUTES1` adds the SDK bits `SQL_CA1_POS_POSITION` (0x00000080),
  `SQL_CA1_POS_UPDATE` (0x00000100), `SQL_CA1_POS_DELETE` (0x00000200),
  `SQL_CA1_POS_REFRESH` (0x00000400), and `SQL_CA1_LOCK_NO_CHANGE`
  (0x00000020, the one supported LockType); `SQL_STATIC_CURSOR_ATTRIBUTES2`
  adds `SQL_CA2_LOCK_CONCURRENCY` (0x00000002); `SQL_SCROLL_CONCURRENCY` adds
  `SQL_SCCO_LOCK` (0x00000002). Forward-only and capability-less static keep
  today's bits. (`SQL_CA1_LOCK_EXCLUSIVE`/`SQL_CA1_LOCK_UNLOCK` stay clear.)
  (Decision 13 spells the CA1 bits in the SDK's `SQL_CA1_POS_*` names. See
  Conflicts.)

Mock sidecar (`test-harness/src/bin/mock_sidecar.rs`) — human oracle only, no
baseline:

- hello: advertise `supports_set_pos: mode == "set-pos"`. Every other mode
  (including the default `ok`) leaves it false, so the existing
  concurrency-substitution tests in `statement_attributes.rs` keep their
  current expectations.
- serve `request::Body::SetPos`: mutate `static_snapshots` in place. REFRESH
  returns a one-row `Page` at the absolute row; UPDATE applies the
  `SetPosValue` cells; DELETE tombstones the row so a later REFRESH/UPDATE of
  it answers `HY109`. Add a tombstone/deleted marker to `StaticSnapshot`
  (today it is only `rows: Vec<Row>`); a fetch may keep returning the row (an
  insensitive static cursor) but a set-pos on a tombstoned row must fail.
- `proto/driver.proto`: add `supports_set_pos = 11` to both hello messages,
  `set_pos = 42` to `Request.body`, the `SetPosRequest`/`SetPosValue` messages,
  and the operation enum.

ADR decision 13's remaining coder-owned surfaces (named by the existing
`docs/conformance-matrix.md` `SQLSetPos` row; not authored here): the ABI test
`set_pos_through_the_dll`, the `set_pos` handler and `supports_set_pos` flag in
the Rust, C#, and Java CSV backends, and the sample dispatchers.

## Scenarios

Names follow the entrypoint without the `SQL` prefix (`set_pos`). One line per
scenario; all are host-only SDK conformance tests in
`test-harness/tests/statement_set_pos.rs`.

- `set_pos_update_then_refresh_reads_new_value` - capability on, static,
  `SQL_CONCUR_LOCK`, rowset 1: UPDATE the bound column to 42 -> `SQL_SUCCESS`,
  status `SQL_ROW_UPDATED`; REFRESH -> `SQL_SUCCESS`, status `SQL_ROW_SUCCESS`,
  bound value 42 (the snapshot mutated).
- `set_pos_refresh_preserves_value_and_sets_success` - capability on, static,
  fetch row 1; REFRESH -> `SQL_SUCCESS`, status `SQL_ROW_SUCCESS`, value still 1.
- `set_pos_delete_then_refresh_is_hy109` - capability on, static, fetch row 1;
  DELETE -> `SQL_SUCCESS`, status `SQL_ROW_DELETED`; REFRESH of the deleted row
  -> `SQL_ERROR`/`HY109`, status `SQL_ROW_ERROR`.
- `set_pos_position_succeeds_without_capability` - default mode (no
  `supports_set_pos`), static, rowset 1, fetch row 1; POSITION -> `SQL_SUCCESS`
  (host-local, never on the wire), status unchanged, a following
  `SQLGetData(1)` reads 1.
- `set_pos_position_zero_is_hy109` - `SQL_POSITION` with `RowNumber = 0` ->
  `SQL_ERROR`/`HY109`.
- `set_pos_multirow_without_bulk_is_hyc00` - `RowNumber = 0` with REFRESH and
  with UPDATE -> `SQL_ERROR`/`HYC00` (bulk deferred).
- `set_pos_row_number_beyond_rowset_is_hy107` - rowset 2, fetch; `RowNumber` 3
  -> `SQL_ERROR`/`HY107`.
- `set_pos_forward_only_is_hy109` - default forward-only cursor, fetch;
  POSITION and UPDATE -> `SQL_ERROR`/`HY109` (forward-only precedes the
  concurrency gate).
- `set_pos_no_cursor_is_hy010` - a never-executed statement -> `SQL_ERROR`/
  `HY010`.
- `set_pos_before_start_and_after_end_are_24000` - static cursor executed but
  not fetched: REFRESH -> `SQL_ERROR`/`24000`; then fetch six rows plus one
  `SQL_NO_DATA` (after end): DELETE -> `SQL_ERROR`/`24000`.
- `set_pos_invalid_operation_and_lock_are_hy092` - operation 99 -> `HY092`;
  valid operation with lock 99 -> `HY092` (before the positioned-row check).
- `set_pos_unsupported_locks_are_hyc00` - `SQL_LOCK_EXCLUSIVE` and
  `SQL_LOCK_UNLOCK` -> `SQL_ERROR`/`HYC00`.
- `set_pos_add_is_hyc00` - `SQL_ADD` -> `SQL_ERROR`/`HYC00`.
- `set_pos_update_delete_read_only_concurrency_is_hy092` - default READ_ONLY
  concurrency, static, fetch; UPDATE and DELETE -> `SQL_ERROR`/`HY092`.
- `set_pos_refresh_without_capability_is_hyc00` - default mode, static, fetch;
  REFRESH -> `SQL_ERROR`/`HYC00`.
- `set_pos_update_no_updatable_columns_is_21s02` - capability on, static, LOCK:
  UPDATE with no bound columns -> `SQL_ERROR`/`21S02`; then a bound column whose
  indicator is `SQL_COLUMN_IGNORE` -> `SQL_ERROR`/`21S02`.
- `set_pos_update_negative_length_is_hy090` - capability on, static, LOCK, bind
  `SQL_C_CHAR`; indicator -7 (not a special value) -> UPDATE `SQL_ERROR`/
  `HY090`.
- `set_pos_update_data_at_execution_length_is_hyc00` - indicator
  `SQL_LEN_DATA_AT_EXEC(0)` (-100) -> UPDATE `SQL_ERROR`/`HYC00`.
- `set_pos_null_status_pointer_succeeds` - capability on, static, LOCK, no
  `SQL_ATTR_ROW_STATUS_PTR`; UPDATE -> `SQL_SUCCESS` (a null status array is not
  an error).
- `set_pos_row_status_norow_target_is_hy109` - capability on, static, rowset 4
  over six rows, status array; second `NEXT` leaves `[SUCCESS, SUCCESS, NOROW,
  NOROW]`; REFRESH `RowNumber` 3 -> `SQL_ERROR`/`HY109`, status[2]
  `SQL_ROW_ERROR`.
- `set_pos_get_functions_reports_supported` - `SQLGetFunctions(dbc, 68)` ->
  `SQL_SUCCESS` with `SQL_TRUE` even without the capability.
- `set_pos_concurrency_with_capability` - capability on: set LOCK ->
  `SQL_SUCCESS`, read back LOCK; set VALUES -> `SQL_SUCCESS_WITH_INFO`/`01S02`,
  read back LOCK (ADR substitute).
- `set_pos_concurrency_without_capability` - default mode: set LOCK and set
  VALUES each `SQL_SUCCESS_WITH_INFO`/`01S02`, read back READ_ONLY.
- `set_pos_update_positions_on_row_and_refreshes_buffered_row` - fix scenario
  (`sqlsetpos-positioning.md`): rowset 2, fetch rows 1-2, bind column 1 as a
  two-element `SQL_C_SLONG` array, set element 1 to 42; UPDATE 2 -> status
  `[SUCCESS, UPDATED]`, `ROW_NUMBER` 2, `SQLGetData(1)` = 42 without REFRESH;
  POSITION 1 then `SQLGetData(1)` = 1.
- `set_pos_delete_positions_on_deleted_row` - fix scenario: rowset 2, fetch rows
  1-2; DELETE 2 -> status `[SUCCESS, DELETED]`, `ROW_NUMBER` `SQL_ERROR`/`HY109`,
  `SQLGetData(1)` `SQL_ERROR`/`HY109`.
- `set_pos_update_rowset_one_refreshes_buffered_row` - fix scenario: rowset 1,
  fetch row 1, bind 42, UPDATE 1 -> `SQL_SUCCESS`, `SQLGetData(1)` = 42 without
  REFRESH.
- `set_pos_update_row_wise_with_bind_offset_reads_target_element` - fix
  scenario: rowset 2, row-wise binding (stride 16) with a bind offset cell of 8
  and base addresses 8 bytes into padded arrays, fetch rows 1-2, set element 1
  to 42; UPDATE 2 -> status `[SUCCESS, UPDATED]`, `ROW_NUMBER` 2,
  `SQLGetData(1)` = 42 (element 1, not element 0); POSITION 1 then
  `SQLGetData(1)` = 1. Covers the row-wise and bind-offset addressing of
  `sqlsetpos-positioning.md` consequence 2.
- `set_pos_update_across_page_boundary_positions_target_row` - fix scenario:
  static, `SQL_CONCUR_LOCK`, query `select n from many_rows` (1250 rows; static
  page cap 500), rowset 600; `SQLFetchScroll(SQL_FETCH_NEXT)` brings rows 1-600
  across pages 1-500 and 501-1000 (buffered page 501-1000, current row 1),
  asserting `data[0] == 1`, `data[1] == 2`, `data[599] == 600` and statuses
  `SUCCESS`; set element 1 to 42, UPDATE 2 -> status `[SUCCESS, UPDATED]`,
  `ROW_NUMBER` 2, `SQLGetData(1)` = 42 without REFRESH; POSITION 501 then
  `SQLGetData(1)` = 501. Covers the O(one page) consequence 4 (ADR 0010
  decision 9).

## Expected outcomes

Result set: `select customer_id from customers order by customer_id` (six rows,
1-6). Expected return/SQLSTATE per scenario; no capture column because there is
no SQL Server capture.

| Scenario | Expected outcome (flex) |
| --- | --- |
| `set_pos_update_then_refresh_reads_new_value` | UPDATE `SQL_SUCCESS`, status UPDATED; REFRESH `SQL_SUCCESS`, status SUCCESS, value 42 |
| `set_pos_refresh_preserves_value_and_sets_success` | REFRESH `SQL_SUCCESS`, status SUCCESS, value 1 |
| `set_pos_delete_then_refresh_is_hy109` | DELETE `SQL_SUCCESS`, status DELETED; REFRESH `SQL_ERROR`/`HY109`, status ERROR |
| `set_pos_position_succeeds_without_capability` | POSITION `SQL_SUCCESS`, status unchanged, `SQLGetData` = 1 |
| `set_pos_position_zero_is_hy109` | `SQL_ERROR`/`HY109` |
| `set_pos_multirow_without_bulk_is_hyc00` | REFRESH and UPDATE `SQL_ERROR`/`HYC00` |
| `set_pos_row_number_beyond_rowset_is_hy107` | `SQL_ERROR`/`HY107` |
| `set_pos_forward_only_is_hy109` | POSITION and UPDATE `SQL_ERROR`/`HY109` |
| `set_pos_no_cursor_is_hy010` | `SQL_ERROR`/`HY010` |
| `set_pos_before_start_and_after_end_are_24000` | REFRESH before start and DELETE after end `SQL_ERROR`/`24000` |
| `set_pos_invalid_operation_and_lock_are_hy092` | `SQL_ERROR`/`HY092` for each |
| `set_pos_unsupported_locks_are_hyc00` | EXCLUSIVE and UNLOCK `SQL_ERROR`/`HYC00` |
| `set_pos_add_is_hyc00` | `SQL_ERROR`/`HYC00` |
| `set_pos_update_delete_read_only_concurrency_is_hy092` | UPDATE and DELETE `SQL_ERROR`/`HY092` |
| `set_pos_refresh_without_capability_is_hyc00` | `SQL_ERROR`/`HYC00` |
| `set_pos_update_no_updatable_columns_is_21s02` | `SQL_ERROR`/`21S02` for no bindings and for an ignored column |
| `set_pos_update_negative_length_is_hy090` | `SQL_ERROR`/`HY090` |
| `set_pos_update_data_at_execution_length_is_hyc00` | `SQL_ERROR`/`HYC00` |
| `set_pos_null_status_pointer_succeeds` | `SQL_SUCCESS` |
| `set_pos_row_status_norow_target_is_hy109` | `SQL_ERROR`/`HY109`, status[2] `SQL_ROW_ERROR` |
| `set_pos_get_functions_reports_supported` | `SQL_SUCCESS`, `SQL_TRUE` |
| `set_pos_concurrency_with_capability` | LOCK `SQL_SUCCESS`/LOCK; VALUES `01S02`/LOCK |
| `set_pos_concurrency_without_capability` | LOCK and VALUES `01S02`/READ_ONLY |
| `set_pos_update_positions_on_row_and_refreshes_buffered_row` | UPDATE `SQL_SUCCESS`, status `[SUCCESS, UPDATED]`, `ROW_NUMBER` 2, `SQLGetData` 42; POSITION 1 then `SQLGetData` 1 |
| `set_pos_delete_positions_on_deleted_row` | DELETE `SQL_SUCCESS`, status `[SUCCESS, DELETED]`, `ROW_NUMBER` `SQL_ERROR`/`HY109`, `SQLGetData` `SQL_ERROR`/`HY109` |
| `set_pos_update_rowset_one_refreshes_buffered_row` | UPDATE `SQL_SUCCESS`, `SQLGetData` 42 |
| `set_pos_update_row_wise_with_bind_offset_reads_target_element` | UPDATE `SQL_SUCCESS`, status `[SUCCESS, UPDATED]`, `ROW_NUMBER` 2, `SQLGetData` 42; POSITION 1 then `SQLGetData` 1 |
| `set_pos_update_across_page_boundary_positions_target_row` | UPDATE `SQL_SUCCESS`, status `[SUCCESS, UPDATED]`, `ROW_NUMBER` 2, `SQLGetData` 42; POSITION 501 then `SQLGetData` 501 |

## Replay plan

- **Class**: every scenario is host-only, no capture. It is not a
  `ScenarioDefinition`, so it carries no `replay`/`portability` field and is not
  added to `REQUIRED_SCENARIOS` or `function-baselines.json`. Were it a baseline
  scenario, each would be `replay: "flex"` / `portability: "portable"`.
- **`DriverApi` methods needed**: none. These are direct-FFI SDK conformance
  tests (`flex_odbc_test_harness::*`); they call `SQLSetPos` and the existing
  `SQLSetStmtAttr`/`SQLGetStmtAttr`/`SQLGetFunctions` entrypoints directly.
- **Replay test location and filter**: `test-harness/tests/statement_set_pos.rs`,
  cargo test target `statement_set_pos` (run with `--test-threads=1`).
- **`PENDING_REPLAY` entries added or removed**: none. There is no baseline
  scenario and no capture, so no `function_baseline_replay.rs` change.
- **Assertions**: direct conformance assertions; `step_matches` does not apply.
- **Per-scenario outcome**: the original 23 scenarios landed with the Phase 9
  `SQLSetPos` slice and are green. The five positioning/refresh fix scenarios
  are frozen in `docs/test-specs/phase-9/sqlsetpos-positioning.md`: they are
  green once the fix task `sqlsetpos-positioning` lands; none is pending after
  that. The cross-page scenario
  `set_pos_update_across_page_boundary_positions_target_row` is green against
  `26cb67de` and is expected to stay green when the host switches to the
  REFRESH follow-up.

## Conflicts / pending

1. **`SQL_ADD`.** The reference says ODBC 3.x drivers must support `SQL_ADD` for
   backward compatibility, but ADR decision 13 defers it to `HYC00`. This spec
   follows the brief's explicit `HYC00` expectation and records the conflict
   for the architect; the ADR is not edited.
2. **Multirow `RowNumber = 0`.** The reference says REFRESH/UPDATE/DELETE with
   `RowNumber = 0` are valid bulk operations; ADR defers them to `HYC00`. The
   `HYC00` outcome is a driver-defined "optional feature not implemented", not a
   contradiction of a required state; the brief specifies `HYC00`.
3. **Concurrency substitution direction.** The reference's stated order
   (VALUES<->ROWVER; LOCK->ROWVER/VALUES) presumes a driver that supports
   optimistic concurrency. Flex supports only READ_ONLY and LOCK, so the
   reference does not say what to substitute when VALUES/ROWVER are unsupported.
   ADR's VALUES/ROWVER->LOCK (capability on) and ->READ_ONLY (capability off) is
   a driver-defined fallback the reference does not forbid. This supersedes the
   older `docs/deferred.md`/`sql-fetch-scroll.md` note that flex substitutes
   read-only because it supports neither.
4. **Capability bit names.** Decision 13 writes `SQL_CA1_POSITION`/
   `SQL_CA1_REFRESH`/`SQL_CA1_UPDATE`/`SQL_CA1_DELETE` and
   `SQL_CA2_UPDATEABLE`/`SQL_CA2_DELETEABLE`. The ODBC 3.5 SDK spells the CA1
   bits `SQL_CA1_POS_POSITION`/`SQL_CA1_POS_UPDATE`/`SQL_CA1_POS_DELETE`/
   `SQL_CA1_POS_REFRESH`, and has no `SQL_CA2_UPDATEABLE`/`SQL_CA2_DELETEABLE`
   bits (positioned update/delete support is the CA1 POS bits plus
   `SQL_CA2_LOCK_CONCURRENCY` and `SQL_SCCO_LOCK`). The spec uses the SDK names;
   the architect should correct decision 13's wording. No test asserts the
   `SQLGetInfo` masks in this slice, so the coder may land the bits separately.
5. **`SQL_COLUMN_IGNORE` value.** The exact macro value could not be read from
   the Windows SDK in this environment; the coder takes it from `sqlext.h`.
6. **`SQL_DIAG_ROW_NUMBER`.** The reference and ADR require a failed row
   operation to set it. These tests assert the SQLSTATE and the
   `SQL_ROW_ERROR` status only; setting the diagnostic field is required
   behavior but is not asserted here (no new `SQLGetDiagField` surface is part
   of this slice).
