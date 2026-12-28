---
id: DEF-2026-12-02-sqlbindcol-column-out-of-range-reference
kind: def
state: resolved
status_text: resolved
title: SQLBindCol column out of range: reference 07009 vs capture SQL_SUCCESS
date: 2026-12-02
track: odbc
order: 366
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLBindCol
- Found by: tester, while capturing `SQLBindCol` (Phase 2)
- Observed: `bind_col_column_out_of_range` binds column 3 of the two-column
  `select customer_id, name from customers order by customer_id` and SQL Server
  returns `SQL_SUCCESS`; the capture shows the ARD count is extended rather
  than rejected.
- Expected: the
  [SQLBindCol reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlbindcol-function?view=sql-server-ver17)
  lists `07009` (invalid descriptor index) for `ColumnNumber` exceeding the
  maximum number of columns in the result set.
- Decision (architect): follow the reference. The host returns
  `SQL_ERROR`/`07009` for a `ColumnNumber` past the result column count.
  SQL Server's captured `SQL_SUCCESS` is a server deviation, not host
  behavior. The scenario stays named `bind_col_column_out_of_range` and keeps
  its capture but is reclassified `flex`/`dm` (reference-only, never
  replayed); `docs/test-specs/phase-2/sql-bind-col.md` states the host rule.
- Pre-execute form (2026-12-15, task `sql-bind-col-pre-execute-capture`): the
  same deviation appears at fetch time when the bind precedes execute. SQL
  Server accepts the bind (no result set exists yet) and its fetch returns
  `SQL_SUCCESS` with an empty indicator for the missing column; the reference's
  `07009` makes the fetch an error, so the host returns `SQL_ERROR`/`07009` at
  the fetch. `bind_col_before_execute_column_out_of_range` and
  `bind_col_before_prepare_execute_column_out_of_range` are `flex`/`dm`
  reference-only.
- Needed: none; the implementation adds the `07009` check.
