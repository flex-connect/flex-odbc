---
id: DEF-2026-12-02-bound-sql-c-wchar-indicators-are-bytes-i
kind: def
state: resolved
status_text: resolved
title: Bound SQL_C_WCHAR indicators are bytes in the capture
date: 2026-12-02
track: odbc
order: 371
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLBindCol
- Found by: tester, while capturing `SQLBindCol` (Phase 2)
- Observed: `bind_col_wchar_target` reports indicator 10 for `"Alice"` on the
  bound path, the same UTF-16 byte count as the SQLGetData capture; the SQL-to-C
  Character table says the indicator is a length in characters.
- Expected: same decision as SQLGetData.
- Decision (architect): bytes. `BufferLength` is byte-oriented and the SQL
  Server driver reports bytes; the fixture records the indicator but matches
  only the return, so replay does not pin the unit.
