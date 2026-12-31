---
id: DEF-2026-12-22-bulk-data-at-execution-need-data
kind: def
state: resolved
status_text: resolved (2026-12-24, data-at-execution-phase-gaps, PR #959)
title: `SQLBulkOperations`/`SQLSetPos` data-at-execution columns return `HYC00` instead of `SQL_NEED_DATA`
date: 2026-12-22
track: odbc
order: 22
source: docs/deferred/archive/2026-12.md
updated: 2026-12-31
---

- Function: SQLBulkOperations, SQLSetPos
- Task: bulk-operations, data-at-execution-phase-gaps
- Found by: reference grill, while ADR 0040 (`bulk-operations`).
- Observed: the reference requires `SQLBulkOperations` and `SQLSetPos` to
  return `SQL_NEED_DATA` when data-at-execution columns are present (the
  `SQLParamData`/`SQLPutData` column flow). ADR 0040 decision 8 keeps
  data-at-execution columns deferred: the host returns `HYC00` at the value
  collection point and never returns `SQL_NEED_DATA`.
- Expected: [SQLBulkOperations](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlbulkoperations-function?view=sql-server-ver17)
  and [SQLSetPos](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetpos-function?view=sql-server-ver17)
  `SQL_NEED_DATA` for data-at-execution columns.
- Needed: a follow-up implementing the column data-at-execution flow
  (`SQLParamData`/`SQLPutData` for columns) for `SQLBulkOperations` and
  `SQLSetPos`; until then this is a documented deviation.
- PR: #959
- Resolved (2026-12-24, data-at-execution-phase-gaps): the host implements the
  column data-at-execution flow for `SQLBulkOperations` (`SQL_ADD`,
  `SQL_UPDATE_BY_BOOKMARK`) and `SQLSetPos` (single-row and multirow
  `SQL_UPDATE`, and the `SQL_ADD` alias). A targeted bound column with
  `SQL_DATA_AT_EXEC` or `SQL_LEN_DATA_AT_EXEC(length)` returns `SQL_NEED_DATA`
  with no request; `SQLParamData` reports each cell's bound address row-major
  and `SQLPutData` supplies chunks under the existing parameter rules; the
  final `SQLParamData` assembles the values and runs the operation through the
  existing bulk/setpos request path; `SQLCancel` ends the sequence. ADR 0040
  decision 8 is amended; tests in `statement_bulk_operations.rs` and
  `statement_set_pos.rs`.
