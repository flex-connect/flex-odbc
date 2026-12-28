---
id: DEF-2026-12-05-ird-reads-before-prepare-or-after-close
kind: def
state: resolved
status_text: resolved
title: IRD reads before prepare or after close return SQL_NO_DATA with HY007
date: 2026-12-05
track: odbc
order: 331
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLGetDescField
- Found by: task-tester, while capturing `SQLGetDescField` (Phase 5)
- Observed: SQLSRV32 returns `SQL_NO_DATA` and posts `HY007` for an IRD record
  read before prepare (`get_desc_field_ird_before_prepare`) and after a
  directly executed statement's cursor is closed
  (`get_desc_field_ird_after_close_cursor`); a prepared statement's IRD reads
  succeed. The reference's Returns prose and SQLSTATE table overlap.
- Decision (architect): follow the capture. The host's directly executed
  statement returns to idle on `SQLCloseCursor`, so `HY007` is accurate; the
  record is out of range, so `SQL_NO_DATA` is the return.
- Needed: none.
