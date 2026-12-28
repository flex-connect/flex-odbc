---
id: DEF-2026-12-01-sqlfetch-advances-the-cursor-but-cannot
kind: def
state: resolved
status_text: resolved
title: SQLFetch advances the cursor but cannot return column data
date: 2026-12-01
track: cross-cutting
order: 403
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: cross-cutting
- Found by: coder, while implementing `SQLFetch` (Phase 2, early)
- Observed: `SQLFetch` returns `SQL_SUCCESS`/`SQL_NO_DATA` and advances the
  cursor over the `Page` buffered by `SQLExecDirect`, but no column value was
  exposed: there was no `SQLBindCol` binding and no `SQLGetData`.
- Expected: the
  [SQLFetch reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlfetch-function?view=sql-server-ver17)
  says fetch returns no data when no columns are bound but still moves the
  cursor; column retrieval belongs to `SQLGetData`/`SQLBindCol`.
- Resolution: ANSI `SQLGetData` with `SQL_C_CHAR` now returns an unbound
  column's value, indicator, and part-read continuation. `SQLBindCol`, other C
  target types, and wide entrypoints remain future work.
