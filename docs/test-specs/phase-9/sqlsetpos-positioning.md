# SQLSetPos positioning (Phase 9)

This is the fix spec for `DEF-2026-12-20-sqlsetpos-update-delete-do-not-position-the-row`
(task `sqlsetpos-positioning`), a D4 separate fix PR. It covers one defect in
the landed Phase 9 `SQLSetPos` slice (`docs/test-specs/phase-9/sqlsetpos.md`):
`SQL_UPDATE` and `SQL_DELETE` did not position the cursor on the target row,
and `SQL_UPDATE` did not refresh the buffered row for the target row.

It is **reference-derived with no SQL Server capture**: every scenario is a
host-only SDK conformance test. Do not add a `ScenarioDefinition`, a
`REQUIRED_SCENARIOS` name, or any `test-data/expected` entry, and do not touch
`tools/sqlserver-baseline`.

## Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetpos-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdata-function?view=sql-server-ver17

## Reference digest

Verbatim from the pages above (fetched 2026-12-22).

### Returns

`SQLSetPos`:

> SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_NEED\_DATA,
> SQL\_STILL\_EXECUTING, SQL\_ERROR, or SQL\_INVALID\_HANDLE.

`SQLGetData`:

> SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_NO\_DATA,
> SQL\_STILL\_EXECUTING, SQL\_ERROR, or SQL\_INVALID\_HANDLE.

### SQLSTATE (rows relied on, verbatim)

`SQLSetPos`:

> | SQLSTATE | Error | Description |
> | --- | --- | --- |
> | HY109 | Invalid cursor position | The cursor associated with the *StatementHandle* was defined as forward-only, so the cursor could not be positioned within the rowset. See the description for the SQL\_ATTR\_CURSOR\_TYPE attribute in **SQLSetStmtAttr**. The *Operation* argument was SQL\_UPDATE, SQL\_DELETE, or SQL\_REFRESH, and the row identified by the *RowNumber* argument had been deleted or had not been fetched. (DM) The *RowNumber* argument was 0, and the *Operation* argument was SQL\_POSITION.**SQLSetPos** was called after **SQLBulkOperations** was called and before **SQLFetchScroll** or **SQLFetch** was called. |

`SQLGetData`:

> | SQLSTATE | Error | Description |
> | --- | --- | --- |
> | HY109 | Invalid cursor position | The cursor was positioned (by **SQLSetPos**, **SQLFetch**, **SQLFetchScroll**, or **SQLBulkOperations**) on a row that had been deleted or could not be fetched. The cursor was a forward-only cursor, and the rowset size was greater than one. |

### RowNumber argument rules (verbatim)

> The *RowNumber* argument specifies the number of the row in the rowset on
> which to perform the operation specified by the *Operation* argument. If
> *RowNumber* is 0, the operation applies to every row in the rowset.
> *RowNumber* must be a value from 0 to the number of rows in the rowset.
>
> Note
>
> In the C language, arrays are 0-based and the *RowNumber* argument is 1-based.
> For example, to update the fifth row of the rowset, an application modifies
> the rowset buffers at array index 4 but specifies a *RowNumber* of 5.
>
> All operations position the cursor on the row specified by *RowNumber*. The
> following operations require a cursor position:
>
> - Positioned update and delete statements.
> - Calls to **SQLGetData**.
> - Calls to **SQLSetPos** with the SQL\_DELETE, SQL\_REFRESH, and SQL\_UPDATE options.
>
> For example, if *RowNumber* is 2 for a call to **SQLSetPos** with an
> *Operation* of SQL\_DELETE, the cursor is positioned on the second row of the
> rowset and that row is deleted. The entry in the implementation row status
> array (pointed to by the SQL\_ATTR\_ROW\_STATUS\_PTR statement attribute) for
> the second row is changed to SQL\_ROW\_DELETED.

### Operation argument rules (verbatim)

> | *Operation*argument | Operation |
> | --- | --- |
> | SQL\_UPDATE | The driver positions the cursor on the row specified by *RowNumber* and updates the underlying row of data with the values in the rowset buffers (the *TargetValuePtr* argument in **SQLBindCol**). It retrieves the lengths of the data from the length/indicator buffers (the *StrLen\_or\_IndPtr* argument in **SQLBindCol**). If the length of any column is SQL\_COLUMN\_IGNORE, the column is not updated. After updating the row, the driver changes the corresponding element of the row status array to SQL\_ROW\_UPDATED or SQL\_ROW\_SUCCESS\_WITH\_INFO (if the row status array exists). It is driver-defined what the behavior is if **SQLSetPos** with an *Operation* argument of SQL\_UPDATE is called on a cursor that contains duplicate columns. The driver can return a driver-defined SQLSTATE, can update the first column that appears in the result set, or perform other driver-defined behavior. The row operation array pointed to by the SQL\_ATTR\_ROW\_OPERATION\_PTR statement attribute can be used to indicate that a row in the current rowset should be ignored during a bulk update. For more information, see "Status and Operation Arrays" later in this function reference. |
> | SQL\_DELETE | The driver positions the cursor on the row specified by *RowNumber* and deletes the underlying row of data. It changes the corresponding element of the row status array to SQL\_ROW\_DELETED. After the row has been deleted, the following are not valid for the row: positioned update and delete statements, calls to **SQLGetData**, and calls to **SQLSetPos** with *Operation* set to anything except SQL\_POSITION. For drivers that support packing, the row is deleted from the cursor when new data is retrieved from the data source. Whether the row remains visible depends on the cursor type. For example, deleted rows are visible to static and keyset-driven cursors but invisible to dynamic cursors. The row operation array pointed to by the SQL\_ATTR\_ROW\_OPERATION\_PTR statement attribute can be used to indicate that a row in the current rowset should be ignored during a bulk delete. For more information, see "Status and Operation Arrays" later in this function reference. |

## Design in force

- **ADR 0010 decision 13.** "`RowNumber` positions the cursor on the target row
  for every operation (so a following `SQLGetData` reads it)." The status array
  becomes `SQL_ROW_UPDATED` on `SQL_UPDATE` and `SQL_ROW_DELETED` on
  `SQL_DELETE`; a failed operation sets `SQL_ROW_ERROR`.
- **ADR 0010 decision 15.** On a scrollable block rowset `SQLGetData` reads the
  positioned row; a positioned row that was deleted or could not be fetched is
  `SQL_ERROR`/`HY109`.

Consequences the host must implement:

1. `SQL_UPDATE` positions the cursor on the absolute row `rowset_first_row +
   RowNumber - 1` and refreshes the buffered row with the updated values, so a
   following `SQLGetData` (with no intervening `SQL_REFRESH`) reads the new
   value, and `SQLGetStmtAttr(SQL_ATTR_ROW_NUMBER)` reports that row.
2. `SQL_UPDATE` reads each bound column's value and indicator from the rowset
   buffer element for `RowNumber` (column-wise binding: array index
   `RowNumber - 1`; row-wise binding: the row's struct), not always element 0.
3. `SQL_DELETE` positions the cursor on the absolute target row and marks it
   deleted. The positioned row is the deleted row: `SQL_ATTR_ROW_NUMBER` is
   `SQL_ERROR`/`HY109` and `SQLGetData` is `SQL_ERROR`/`HY109` (it must not
   read the previously current row).
4. The wire protocol is unchanged; the sidecar's `set_pos` reply already
   carries the mutated row/snapshot. A block rowset spanning sidecar pages
   keeps the host O(one page) (ADR 0010 decision 9): when the `SQL_UPDATE`
   target row is outside the buffered page, the host obtains the mutated row
   through the existing `set_pos` REFRESH operation (one-row page, no wire
   change) and makes it the current row.

## Scenarios

Names follow the entrypoint without the `SQL` prefix (`set_pos`). One line per
scenario; all are host-local SDK conformance tests. Query:
`select customer_id from customers order by customer_id` (six rows, 1-6),
static cursor, `SQL_CONCUR_LOCK`, mock sidecar `set-pos` mode.

- `set_pos_update_positions_on_row_and_refreshes_buffered_row` - rowset 2,
  `SQLFetchScroll(SQL_FETCH_NEXT)` fetches rows 1-2 (current row 1); bind
  column 1 `SQL_C_SLONG` as a two-element array, set element 1 to 42 with
  indicator 0; `SQLSetPos(SQL_UPDATE, 2)` -> `SQL_SUCCESS`, status
  `[SQL_ROW_SUCCESS, SQL_ROW_UPDATED]`, `SQL_ATTR_ROW_NUMBER` -> `SQL_SUCCESS`
  with 2, `SQLGetData(1, SQL_C_SLONG)` (no `SQL_REFRESH`) -> `SQL_SUCCESS` with
  42; then `SQLSetPos(SQL_POSITION, 1)` -> `SQL_SUCCESS` and `SQLGetData(1)`
  reads the unchanged row 1 value 1.
- `set_pos_delete_positions_on_deleted_row` - rowset 2, fetch rows 1-2 (current
  row 1); `SQLSetPos(SQL_DELETE, 2)` -> `SQL_SUCCESS`, status
  `[SQL_ROW_SUCCESS, SQL_ROW_DELETED]`; `SQL_ATTR_ROW_NUMBER` ->
  `SQL_ERROR`/`HY109`; `SQLGetData(1)` -> `SQL_ERROR`/`HY109` (not row 1's
  value).
- `set_pos_update_rowset_one_refreshes_buffered_row` - rowset 1, fetch row 1,
  bind 42, `SQLSetPos(SQL_UPDATE, 1)` -> `SQL_SUCCESS`, status
  `[SQL_ROW_UPDATED]`, `SQLGetData(1, SQL_C_SLONG)` (no `SQL_REFRESH`) ->
  `SQL_SUCCESS` with 42.
- `set_pos_update_row_wise_with_bind_offset_reads_target_element` - rowset 2,
  row-wise binding (`SQL_ATTR_ROW_BIND_TYPE` 16) with a bind offset cell of 8
  and base addresses 8 bytes into padded arrays; fetch rows 1-2 (element 0 at
  base + 8, element 1 at base + 8 + 16), set element 1 to 42, `SQLSetPos(
  SQL_UPDATE, 2)` -> `SQL_SUCCESS`, status `[SQL_ROW_SUCCESS,
  SQL_ROW_UPDATED]`, `SQL_ATTR_ROW_NUMBER` -> `SQL_SUCCESS` with 2,
  `SQLGetData(1)` -> `SQL_SUCCESS` with 42 (element 1, not element 0); then
  `SQLSetPos(SQL_POSITION, 1)` and `SQLGetData(1)` -> `SQL_SUCCESS` with 1.
  Covers consequence 2's row-wise and bind-offset addressing.
- `set_pos_update_across_page_boundary_positions_target_row` - static,
  `SQL_CONCUR_LOCK`, query `select n from many_rows` (1250 rows; static page
  cap 500), rowset 600: `SQLFetchScroll(SQL_FETCH_NEXT)` brings rows 1-600
  across two sidecar pages (1-500 then 501-1000), so the buffered page is
  501-1000 and the current row is 1; `data[0] == 1`, `data[1] == 2`,
  `data[599] == 600`, status `[0]`/`[1]` `SQL_ROW_SUCCESS`; set element 1 to
  42 and `SQLSetPos(SQL_UPDATE, 2)` -> `SQL_SUCCESS`, status
  `[SQL_ROW_SUCCESS, SQL_ROW_UPDATED]`, `SQL_ATTR_ROW_NUMBER` -> `SQL_SUCCESS`
  with 2, `SQLGetData(1)` (no `SQL_REFRESH`) -> `SQL_SUCCESS` with 42; then
  `SQLSetPos(SQL_POSITION, 501)` -> `SQL_SUCCESS` and `SQLGetData(1)` reads
  501 (a row in the buffered page). Covers the O(one page) consequence 4.
- `get_data_block_rowset_deleted_other_row_is_hy109` - revised existing test in
  `test-harness/tests/statement_get_data.rs`: static, rowset 2, `NEXT`,
  `SQLSetPos(SQL_DELETE, 2)` -> `SQL_SUCCESS`; `SQLGetData(1)` ->
  `SQL_ERROR`/`HY109`.

## Expected outcomes

| Scenario | Expected outcome (flex) |
| --- | --- |
| `set_pos_update_positions_on_row_and_refreshes_buffered_row` | UPDATE `SQL_SUCCESS`, status `[SUCCESS, UPDATED]`, `ROW_NUMBER` 2, `SQLGetData` 42; `SQL_POSITION 1` then `SQLGetData` 1 |
| `set_pos_delete_positions_on_deleted_row` | DELETE `SQL_SUCCESS`, status `[SUCCESS, DELETED]`, `ROW_NUMBER` `SQL_ERROR`/`HY109`, `SQLGetData` `SQL_ERROR`/`HY109` |
| `set_pos_update_rowset_one_refreshes_buffered_row` | UPDATE `SQL_SUCCESS`, status `[UPDATED]`, `SQLGetData` 42 |
| `set_pos_update_row_wise_with_bind_offset_reads_target_element` | UPDATE `SQL_SUCCESS`, status `[SUCCESS, UPDATED]`, `ROW_NUMBER` 2, `SQLGetData` 42; `SQL_POSITION 1` then `SQLGetData` 1 |
| `set_pos_update_across_page_boundary_positions_target_row` | UPDATE `SQL_SUCCESS`, status `[SUCCESS, UPDATED]`, `ROW_NUMBER` 2, `SQLGetData` 42; `SQL_POSITION 501` then `SQLGetData` 501 |
| `get_data_block_rowset_deleted_other_row_is_hy109` | DELETE `SQL_SUCCESS`, `SQLGetData` `SQL_ERROR`/`HY109` |

## Replay plan

- **Class**: every scenario is host-local, no capture. It is not a
  `ScenarioDefinition`, so it carries no `replay`/`portability` field and is not
  added to `REQUIRED_SCENARIOS` or `function-baselines.json`. Were it a baseline
  scenario, each would be `replay: "flex"` / `portability: "portable"`.
- **`DriverApi` methods needed**: none. Direct-FFI SDK conformance tests
  (`flex_odbc_test_harness::*`) calling `SQLSetPos`, `SQLGetStmtAttr`,
  `SQLGetData`, `SQLBindCol`, and `SQLFetchScroll` directly.
- **Replay test location and filter**: `test-harness/tests/statement_set_pos.rs`
  (five `set_pos_*` tests) and `test-harness/tests/statement_get_data.rs` (the
  revised `get_data_block_rowset_deleted_other_row_is_hy109`), run with
  `--test-threads=1`.
- **`PENDING_REPLAY` entries added or removed**: none. No baseline scenario and
  no capture, so no `function_baseline_replay.rs` change.
- **Assertions**: direct conformance assertions; `step_matches` does not apply.
- **Per-scenario outcome**: all six are red against the pre-fix host and are
  green once the positioning and update-refresh fix lands; none is pending
  after that. The row-wise bind-offset scenario
  `set_pos_update_row_wise_with_bind_offset_reads_target_element` is green
  against the `f3d047a4` implementation. The cross-page scenario
  `set_pos_update_across_page_boundary_positions_target_row` is green against
  `26cb67de` and is expected to stay green when the host switches to the
  REFRESH follow-up.

## Conflicts / pending

- None. The reference and ADR 0010 decisions 13 and 15 agree on positioning,
  the status transitions, and the `HY109` consequence for a deleted positioned
  row. The existing phase-2 spec sentence "Deleting another row of the rowset
  leaves the positioned row readable" was wrong and is corrected in this
  fixture.
