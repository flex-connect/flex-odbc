---
id: DEF-2026-12-20-sqlsetpos-update-delete-do-not-position-the-row
kind: def
state: resolved
status_text: resolved (2026-12-22, task sqlsetpos-positioning)
title: `SQLSetPos` `SQL_UPDATE`/`SQL_DELETE` do not make the target row current
date: 2026-12-20
track: odbc
order: 37
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLSetPos
- Task: sqlsetpos-positioning
- Found by: reviewer, while `block-cursor-sqlgetdata`.
- Observed: `SQLSetPos(SQL_UPDATE, RowNumber)` and `SQLSetPos(SQL_DELETE,
  RowNumber)` write the row status (and mark the row deleted for `SQL_DELETE`)
  but do not move the cursor's current row to `RowNumber`; a following
  `SQLGetData` reads the previously current row. ADR 0010 decision 13 says
  "RowNumber positions the cursor on the target row for every operation (so a
  following SQLGetData reads it)", and the SQLSetPos reference says "All
  operations position the cursor on the row specified by RowNumber".
- Expected: [SQLSetPos](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetpos-function?view=sql-server-ver17)
  and ADR 0010 decision 13.
- Needed: position the cursor on the target row for `SQL_UPDATE`/`SQL_DELETE`
  (and refresh the buffered row on update), with a host-local test; separate
  fix PR per D4.
- Resolved: the host positions the cursor on the target row for `SQL_UPDATE`/`SQL_DELETE` and refreshes the buffered row from the updated rowset element on UPDATE (`sdk/src/odbc/ffi/statement/fetch.rs`, `sdk/src/odbc/result_set.rs`); covered by the host-local tests `set_pos_update_positions_on_row_and_refreshes_buffered_row`, `set_pos_delete_positions_on_deleted_row`, `set_pos_update_rowset_one_refreshes_buffered_row`, and `get_data_block_rowset_deleted_other_row_is_hy109`.
