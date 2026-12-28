---
id: DEF-2026-12-06-sqlgetdescfieldw-odd-bufferlength-refere
kind: def
state: resolved
status_text: resolved (follow the capture)
title: SQLGetDescFieldW odd BufferLength: reference requires even, SQLSRV32 tolerates
date: 2026-12-06
track: odbc
order: 291
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLGetDescField
- Found by: task-tester, while capturing `SQLGetDescFieldW` (Phase 5)
- Observed: the reference says a Unicode value's `BufferLength` "must be an
  even number" but defines no error for an odd value; its SQLSTATE table
  defines `HY090` only for a negative `BufferLength`. SQLSRV32/odbc32 with
  `BufferLength` 7 on IRD `SQL_DESC_TYPE_NAME` return
  `SQL_SUCCESS_WITH_INFO`/`01004`, text `"nv"`, `StringLengthPtr` 16
  (`get_desc_field_w_odd_buffer_length`).
- Decision (architect): follow the capture. "Must be even" is a caller
  precondition and the SQLSTATE table defines no odd outcome, so the capture is
  the oracle. The host treats `BufferLength` as bytes and copies
  `floor((BufferLength - 2) / 2)` whole units. This deliberately diverges from
  the `SQLColAttributeW`/`SQLGetInfoW` HY090-on-odd rule because those
  functions' SQLSTATE tables cover an invalid buffer length and this one's does
  not. The scenario is a golden target with no `PENDING_REPLAY` entry; the
  capture is unchanged.
- Needed: none.
