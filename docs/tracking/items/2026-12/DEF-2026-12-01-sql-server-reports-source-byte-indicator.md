---
id: DEF-2026-12-01-sql-server-reports-source-byte-indicator
kind: def
state: resolved
status_text: resolved
title: SQL Server reports source-byte indicators for NVARCHAR-to-SQL_C_CHAR partial reads
date: 2026-12-01
track: odbc
order: 399
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLGetData
- Found by: tester, while capturing `SQLGetData` (Phase 2)
- Observed: in `get_data_truncation`, `select name` (NVARCHAR(64)) is read with
  `SQL_C_CHAR`. `BufferLength` 3 returns `SQL_SUCCESS_WITH_INFO`/`01004` with
  indicator 9 and text `"A"`; the follow-up `BufferLength` 64 call returns
  `SQL_SUCCESS` with indicator 4 and text `"lice"`. In
  `get_data_buffer_length_zero`, `BufferLength` 0 on the same column returns
  `SQL_SUCCESS_WITH_INFO`/`01004` with indicator 10 and empty text. For
  `"Alice"` the reference says the indicator is "the length of the data after
  conversion and before truncation due to BufferLength" (5 as ANSI text), while
  the capture reports 9/10 (and 4 on the final call).
- Expected: [SQLGetData reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdata-function?view=sql-server-ver17),
  "Retrieving Data with SQLGetData" step 7.
- Decision (architect): follow the reference, not the SQL Server values. The
  indicator is the converted length available before this call's truncation (5
  for `"Alice"`) and the remaining length on a continuation (3). The fixture
  leaves `result` unmatched on the truncation and zero-buffer steps, so replay
  passes with reference semantics.
- Needed: none; the host implements the reference semantics and the fixture
  stays unchanged.
