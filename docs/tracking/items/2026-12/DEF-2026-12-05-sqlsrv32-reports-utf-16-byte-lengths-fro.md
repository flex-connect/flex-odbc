---
id: DEF-2026-12-05-sqlsrv32-reports-utf-16-byte-lengths-fro
kind: def
state: resolved
status_text: resolved (2026-12-23, task sql-get-desc-field-deferred-closeout)
title: SQLSRV32 reports UTF-16 byte lengths from ANSI SQLGetDescField
date: 2026-12-05
track: odbc
order: 328
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLGetDescField
- Found by: task-tester, while capturing `SQLGetDescField` (Phase 5)
- Observed: `SQLGetDescField` for an IRD `SQL_DESC_TYPE_NAME` truncation
  (`get_desc_field_character_truncation`, BufferLength 4) writes the ANSI text
  `"nva"` but returns `StringLengthPtr` 16 for `"nvarchar"` (8 ANSI bytes).
  `SQLColAttribute` reports 8 for the same field.
- Expected: [SQLGetDescField
  reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdescfield-function?view=sql-server-ver17)
  — `StringLengthPtr` is the total number of bytes available excluding the
  NUL. This is a reference/capture conflict.
- Decision (architect): the host follows the reference and reports the ANSI
  byte count (8), consistent with its `SQLColAttribute`. The captured scenario
  stays in `PENDING_REPLAY`; the capture is not changed. Escalated to the user
  in the task handoff.
- Needed: none unless the user prefers mirroring SQLSRV32; then the host
  would double the ANSI length for `SQL_DESC_TYPE_NAME` only, which is not
  recommended.
- Resolved (2026-12-23, sql-get-desc-field-deferred-closeout): closed as a
  permanent documented capture deviation. Verified against the host and the
  reference: the ANSI `SQLGetDescField` character path
  (`write_output_string_whole_chars`) reports `encode_ansi(source).len()` in
  `StringLengthPtr`, so `SQL_DESC_TYPE_NAME` `"nvarchar"` reports 8 ANSI
  bytes, consistent with `SQLColAttribute`; the reference's `StringLengthPtr`
  rule is the total byte count excluding the NUL. `get_desc_field_character_truncation`
  remains an explicit `PENDING_REPLAY` entry and the SQLSRV32 capture stays
  16. No host, baseline, or capture change.
