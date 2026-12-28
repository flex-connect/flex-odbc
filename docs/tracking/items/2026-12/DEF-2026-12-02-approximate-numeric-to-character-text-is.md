---
id: DEF-2026-12-02-approximate-numeric-to-character-text-is
kind: def
state: resolved
status_text: resolved
title: Approximate-numeric-to-character text is driver-specific
date: 2026-12-02
track: odbc
order: 387
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLGetData
- Found by: tester, while capturing the `SQLGetData` C target types (Phase 2)
- Observed: `get_data_double_targets` reads 4.5 with `SQL_C_CHAR` and captures
  `"4.5"`. During iteration, reading the second row (3.8) produced
  `"3.7999999999999998"`, so the SQL Server format is not the shortest
  round-trip form. The SQL-to-C Numeric table defines range and truncation but
  not the exact text format.
- Expected: [SQL to C: Numeric](https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/sql-to-c-numeric?view=sql-server-ver17)
  and the SQL Server capture.
- Decision (architect): the host renders `SQL_C_FLOAT`/`SQL_C_DOUBLE` with the
  shortest round-trip form (`4.5`, `3.8`). The fixture records the captured
  text but matches only the return, so the driver-specific text is not pinned.
