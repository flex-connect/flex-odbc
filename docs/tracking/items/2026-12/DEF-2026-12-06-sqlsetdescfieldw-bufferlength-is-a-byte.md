---
id: DEF-2026-12-06-sqlsetdescfieldw-bufferlength-is-a-byte
kind: def
state: resolved
status_text: resolved (follow the reference and the read precedent)
title: SQLSetDescFieldW BufferLength is a byte count and the page defines no even rule
date: 2026-12-06
track: odbc
order: 295
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLSetDescFieldW
- Found by: task-tester, while capturing `SQLSetDescFieldW` (Phase 5)
- Observed: the SQLSetDescField page states "For character string data, this
  argument should contain the number of bytes in the string" and defines no
  `SQLWCHAR`-unit or even-length rule for a wide call, unlike
  `SQLGetDescFieldW` (which requires an even `BufferLength`). SQLSRV32 rejects
  the only writable character field, IPD `SQL_DESC_NAME`, with `HY092` for
  every length, so the capture cannot distinguish units from bytes.
- Expected: `docs/test-specs/phase-5/sql-set-desc-field-w.md` reference digest;
  `docs/test-specs/phase-5/sql-get-desc-field-w.md` conflict 3 (byte counts).
- Decision (architect): the wide form counts `BufferLength` in UTF-16LE bytes,
  consistent with the page's byte wording and `SQLGetDescFieldW`. An odd byte
  length is a caller-precondition gap the host accepts and floors to whole
  units, matching the `SQLGetDescFieldW` odd-`BufferLength` decision. The
  queue's "SQLWCHAR-unit lengths" wording is superseded. Host unit tests cover
  storage and terminator handling; no `PENDING_REPLAY` entry for this.
