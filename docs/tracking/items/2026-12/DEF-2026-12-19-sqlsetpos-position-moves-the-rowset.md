---
id: DEF-2026-12-19-sqlsetpos-position-moves-the-rowset
kind: def
state: resolved
status_text: resolved (2026-12-20, sqlsetpos-position-rowset)
title: `SQLSetPos(SQL_POSITION)` moves the rowset start
date: 2026-12-19
track: odbc
order: 47
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLSetPos
- Found by: reviewer, while `11-stmt-state-conformance` (scenario 14).
- Observed: `position_cursor_row` (`sdk/src/odbc/handles/statement.rs`) sets
  `RowsetPosition::At(absolute)` after `SQL_POSITION`, so a later `SQL_REFRESH`
  with `RowNumber` 1 targets the positioned row (absolute row 2) instead of the
  first row of the rowset. The task goal item 14 and scenario 14 pin this
  behavior.
- Expected: the ODBC reference defines `RowNumber` as the row in the current
  rowset and `SQL_POSITION` positions the cursor within the rowset without
  moving it; `SQL_REFRESH` with `RowNumber` 1 should refresh the rowset's first
  row.
- Needed: decide whether to keep the task-goal behavior (documented deviation)
  or keep `RowsetPosition` as the rowset start and track the cursor row
  separately; update the spec/test if changed.
- Resolved: task `sqlsetpos-position-rowset`: `position_cursor_row`
  (`sdk/src/odbc/handles/statement.rs`) now makes the absolute row current
  without changing `RowsetPosition`, so the rowset start stays put and
  `SQL_REFRESH` with `RowNumber` 1 targets the rowset's first row; the unit
  test `positioning_the_cursor_keeps_the_rowset_start` pins it.
