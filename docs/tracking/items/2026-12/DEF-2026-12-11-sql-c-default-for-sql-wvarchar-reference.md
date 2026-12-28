---
id: DEF-2026-12-11-sql-c-default-for-sql-wvarchar-reference
kind: def
state: resolved
status_text: resolved (2026-12-23, task sql-get-data-deferred-closeout)
title: SQL_C_DEFAULT for SQL_WVARCHAR: reference SQL_C_WCHAR vs capture SQL_C_CHAR
date: 2026-12-11
track: odbc
order: 139
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLGetData
- Found by: tester, while capturing the remaining SQL-to-C targets (Phase 2)
- Observed: `get_data_default_wvarchar_deviation` reads a `SQL_WVARCHAR` column
  with `SQL_C_DEFAULT` and SQLSRV32 returns ANSI `"Alice"` (indicator 5);
  `bind_col_default_wvarchar_deviation` binds the same and the bound buffer
  holds ANSI bytes. The default C data type appendix maps `SQL_WVARCHAR` to
  `SQL_C_WCHAR`.
- Expected: [Default C data types](https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/default-c-data-types?view=sql-server-ver17),
  which the host follows (wide text).
- Needed: the two scenarios are `PENDING_REPLAY` with the deviation reason; the
  host expectation is the reference's wide result. Resolve by capturing a
  driver that follows the appendix, or keep the deviation permanently.
- Resolved (2026-12-23, sql-get-data-deferred-closeout): accepted as a permanent
  documented deviation; the host resolves `SQL_C_DEFAULT` over `SQL_WVARCHAR`
  to `SQL_C_WCHAR` per the appendix, and both scenarios stay `PENDING_REPLAY`
  with the deviation reason.
