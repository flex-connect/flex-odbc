---
id: DEF-2026-12-02-bound-sql-c-char-truncation-indicator-is
kind: def
state: resolved
status_text: resolved
title: Bound SQL_C_CHAR truncation indicator is a SQL Server source length
date: 2026-12-02
track: odbc
order: 370
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLBindCol
- Found by: tester, while capturing `SQLBindCol` (Phase 2)
- Observed: `bind_col_char_truncation` binds `"Alice"` with a 3-byte
  `SQL_C_CHAR` buffer; the fetch is `SQL_SUCCESS_WITH_INFO`/`01004` with text
  `"Al"` and indicator 8. The reference defines the indicator as the length of
  the data available to return after conversion and before truncation (5).
- Expected: the [SQLBindCol
  reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlbindcol-function?view=sql-server-ver17)
  and the SQL-to-C Character table.
- Decision (architect): follow the reference. The host reports the converted
  length before this call's truncation (5 for `"Alice"` into a 3-byte buffer),
  not SQL Server's captured 8. The fixture records 8 but matches only the
  return and `01004`, so no capture change is needed.
- Needed: none; the implementation uses the same converted-length rule as
  SQLGetData.
