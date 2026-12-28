---
id: DEF-2026-12-06-sqlgetdescrec-negative-bufferlength-is-h
kind: def
state: resolved
status_text: resolved
title: SQLGetDescRec negative `BufferLength` is HY009
date: 2026-12-06
track: odbc
order: 304
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLGetDescRec
- Found by: task-tester, while capturing `SQLGetDescRec` (Phase 5)
- Observed: the SQLGetDescRec page states no rule for a negative `BufferLength`
  and lists neither HY090 nor HY009. SQLSRV32/the Driver Manager returns
  SQL_ERROR/HY009 ("Invalid argument value") for `get_desc_rec_negative_buffer_length`
  (BufferLength -1 on NAME); the companion SQLGetDescField page and its capture
  use HY090 for the same character-buffer rule.
- Decision (architect, 2026-12-06): the reference gap is resolved by the
  SQLGetDescField parity rule — SQL_ERROR/`HY090` for a negative BufferLength on
  the character NAME. `get_desc_rec_negative_buffer_length` is an explicit
  `PENDING_REPLAY` entry recording the captured HY009.
