---
id: DEF-2026-12-05-ansi-sqlnativesql-lengths-are-bytes-not
kind: def
state: resolved
status_text: resolved (2026-12-12)
title: ANSI SQLNativeSql lengths are bytes, not the reference's characters
date: 2026-12-05
track: odbc
order: 324
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLNativeSql
- Found by: architect, while settling the passthrough contract
- Observed: the reference describes `TextLength1`, `BufferLength`, and
  `TextLength2Ptr` in characters. The ANSI entrypoint receives `SQLCHAR`, and
  the host and the SQL Server ANSI ABI treat ANSI lengths as active-code-page
  bytes. Every capture is ASCII, so bytes and characters coincide and the
  oracle cannot distinguish the two readings.
- Expected: [SQLNativeSql
  reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlnativesql-function?view=sql-server-ver17)
  — the wide form is where `SQLWCHAR` unit counts matter; the ANSI byte
  convention is the host's.
- Resolved: the ODBC [Unicode Function
  Arguments](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/unicode-function-arguments?view=sql-server-ver17)
  page defines the term — "Count-of-characters refers to the number of bytes
  (octets) for ANSI functions and the number of WCHAR (16-bit words) for
  UNICODE functions", with a DBCS or MBCS character composed of multiple
  counted bytes. The ANSI byte counts are the reference behavior, so the host
  needs no change; `docs/test-specs/phase-5/sql-native-sql.md` records the
  verbatim digest and the settled rule. A DBCS capture is no longer needed to
  settle the reading; the capture host runs a single-byte active code page, so
  no discriminating scenario was added.
- Needed: none. The wide unit counts stay pinned separately by the
  `SQLNativeSqlW` scenarios.
