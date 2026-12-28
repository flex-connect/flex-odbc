---
id: DEF-2026-12-06-sqlgetdescrec-posts-no-hy007-for-an-unpo
kind: def
state: resolved
status_text: resolved
title: SQLGetDescRec posts no HY007 for an unpopulated IRD
date: 2026-12-06
track: odbc
order: 303
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLGetDescRec
- Found by: task-tester, while capturing `SQLGetDescRec` (Phase 5)
- Observed: the reference's SQLSTATE table lists HY007 when the IRD's statement
  has not been prepared or executed. SQLSRV32 returns SQL_NO_DATA and posts no
  SQLSTATE for `get_desc_rec_ird_before_prepare` and
  `get_desc_rec_ird_after_close_cursor`; the analogous SQLGetDescField captures
  (`get_desc_field_ird_before_prepare`, `get_desc_field_ird_after_close_cursor`)
  return SQL_NO_DATA with HY007.
- Decision (architect, 2026-12-06): follow the reference and the established
  SQLGetDescField host rule — SQL_NO_DATA/`HY007` for an IRD whose statement is
  not prepared or executed. Both scenarios are explicit `PENDING_REPLAY`
  entries. A prepared statement's IRD read after its cursor is closed still
  succeeds (conflict 6 in the spec), consistent with SQLGetDescField.
