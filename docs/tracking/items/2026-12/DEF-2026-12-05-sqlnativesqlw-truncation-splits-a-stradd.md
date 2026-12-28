---
id: DEF-2026-12-05-sqlnativesqlw-truncation-splits-a-stradd
kind: def
state: resolved
status_text: resolved
title: SQLNativeSqlW truncation splits a straddling surrogate pair
date: 2026-12-05
track: odbc
order: 325
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLNativeSql
- Found by: task-tester, while capturing `SQLNativeSqlW` (Phase 5)
- Observed: the legacy SQL Server driver (SQLSRV32.DLL 10.00.26100) truncates
  `SELECT '😀'` (11 SQLWCHAR units) to `BufferLength` 10 by keeping the eight
  ASCII units plus the high surrogate, returning `01004` and 11 units; the lone
  surrogate decodes lossily to U+FFFD.
- Resolved: the architect decided the capture is the oracle. The reference only
  requires truncation to `BufferLength` minus the NUL unit and is silent on
  surrogate boundaries, and `SQLGetCursorNameW` already splits a straddling
  pair. The host mirrors the captured unit-boundary split, so
  `native_sql_w_truncated_surrogate_pair` is flex/portable and replays when the
  entrypoint lands; no `PENDING_REPLAY` entry.
- Needed: none in the fixture; the implementation copies `BufferLength - 1`
  SQLWCHAR units even when the last one is a lone high surrogate.
