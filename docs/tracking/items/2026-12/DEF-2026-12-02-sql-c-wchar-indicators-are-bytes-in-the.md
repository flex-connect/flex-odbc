---
id: DEF-2026-12-02-sql-c-wchar-indicators-are-bytes-in-the
kind: def
state: resolved
status_text: resolved
title: SQL_C_WCHAR indicators are bytes in the capture, characters in the reference
date: 2026-12-02
track: odbc
order: 386
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLGetData
- Found by: tester, while capturing the `SQLGetData` C target types (Phase 2)
- Observed: `get_data_integer_targets` returns indicator 2 for `"1"`,
  `get_data_varchar_to_wchar` returns 4 for `"US"`, and
  `get_data_wvarchar_wchar_truncation` returns 10 for `"Alice"` in a 4-byte
  buffer. Those are UTF-16 byte counts; the SQL-to-C Character table lists the
  `SQL_C_WCHAR` indicator as "Length of data in characters" (1, 2, and 5
  respectively).
- Expected: [SQL to C: Character](https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/sql-to-c-character?view=sql-server-ver17)
  and [SQLGetData](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdata-function?view=sql-server-ver17)
  step 7 (length/indicator).
- Needed: decide whether the host reports bytes (SQL Server's behavior) or
  characters (the table's wording) for `SQL_C_WCHAR`. The fixture records the
  captured indicator and matches only the return for the wide steps.
- Decision (architect): bytes. `SQLGetData`'s `BufferLength` is defined in bytes
  and the SQL Server capture reports UTF-16 byte counts; the appendix table's
  "characters" wording is not adopted. The fixture's wide steps match only the
  return, so replay does not pin the unit.
