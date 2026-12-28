---
id: DEF-2026-12-06-sqlgetdescrec-lengthptr-returns-sql-desc
kind: def
state: resolved
status_text: resolved
title: SQLGetDescRec `LengthPtr` returns SQL_DESC_LENGTH on the IRD
date: 2026-12-06
track: odbc
order: 302
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLGetDescRec
- Found by: task-tester, while capturing `SQLGetDescRec` (Phase 5)
- Observed: the reference says `LengthPtr` returns SQL_DESC_OCTET_LENGTH, but
  SQLSRV32 returns SQL_DESC_LENGTH for IRD records (`get_desc_rec_ird_after_prepare`:
  10 for INT record 1, where SQLGetDescField reports LENGTH 10 and
  OCTET_LENGTH 4; `get_desc_rec_ird_datetime_subtype`: 23 for DATETIME record 6).
  On an explicit descriptor the same call returns the SQL_DESC_OCTET_LENGTH that
  was set (4; its LENGTH is 0), so SQLSRV32 disagrees with itself between IRD
  and explicit records.
- Decision (architect, 2026-12-06): follow the reference — the host returns
  SQL_DESC_OCTET_LENGTH on every descriptor type, matching SQLGetDescField
  (INT 4, DATETIME 16). The four IRD scenarios
  (`get_desc_rec_ird_after_prepare`, `get_desc_rec_ird_after_execute`,
  `get_desc_rec_ird_datetime_subtype`, and
  `get_desc_rec_ird_after_prepared_close_cursor`) are explicit
  `PENDING_REPLAY` entries recording the captured SQL_DESC_LENGTH values
  (10, 10, 23, 10). The capture is unchanged.
