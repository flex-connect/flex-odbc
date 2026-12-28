---
id: DEF-2026-12-02-sqlbindcol-before-execute-and-the-ard-fi
kind: def
state: resolved
status_text: resolved
title: SQLBindCol before execute and the ARD field API are not captured
date: 2026-12-02
track: odbc
order: 365
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLBindCol
- Found by: coder, while implementing `SQLBindCol` (Phase 2)
- Observed: the host accepts a bind before the statement is executed and defers
  the column-number check to the first fetch; a binding to a column past the
  eventual result therefore fails that fetch with `07009`.
  `SQLGetDescField`/`SQLSetDescField` and
  `SQL_ATTR_ROW_BIND_OFFSET_PTR` did not exist, and `SQLSetStmtAttr`/
  `SQLGetStmtAttr` rejected row-wise and offset behavior with `HYC00`, so an
  application could not adjust the ARD or use row-wise binding, arrays, or
  offsets.
- Expected: the
  [SQLBindCol reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlbindcol-function?view=sql-server-ver17)
  allows binding at any time; descriptor fields and row-wise/array binding are
  ADR 0003 sequencing step 3's `SQLSetStmtAttr`/descriptor work.
- Resolved (2026-12-07, task `5-row-wise-binding`): the descriptor field API
  landed in Phase 5, and `SQL_ATTR_ROW_BIND_TYPE`/`SQL_ATTR_ROW_BIND_OFFSET_PTR`
  now store the ARD `SQL_DESC_BIND_TYPE`/`SQL_DESC_BIND_OFFSET_PTR` headers that
  `SQLFetch` applies in row-wise mode. The pre-execute bind capture remained
  open.
- Resolved (2026-12-15, task `sql-bind-col-pre-execute-capture`): four
  scenarios pin the pre-execute timing. `bind_col_before_exec_direct` and
  `bind_col_before_prepare_execute` bind before execute, succeed with no result
  set, and the next fetch writes the buffer (both replay green).
  `bind_col_before_execute_column_out_of_range` and
  `bind_col_before_prepare_execute_column_out_of_range` bind a column outside
  the eventual result: SQL Server accepts the bind and its fetch also returns
  `SQL_SUCCESS` with an empty indicator, while the reference's `07009` makes
  the fetch an error; the host follows the reference and the scenarios are
  reference-only.
- Needed: none.
