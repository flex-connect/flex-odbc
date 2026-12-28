---
id: DEF-2026-12-02-sqlrowcount-for-searched-dml-needs-the-r
kind: def
state: resolved
status_text: resolved (task `1-sql-row-count-searched-dml`)
title: SQLRowCount for searched DML needs the response status shape
date: 2026-12-02
track: cross-cutting
order: 394
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: cross-cutting
- Found by: architect, while designing the metadata slice (ADR 0003)
- Observed: the interim `SQLRowCount` returns `-1` for a non-empty SELECT and a
  successful non-query, and `0` for a zero-row result set.
  Searched-DML counts need `SQL_NO_DATA`/`SQL_SUCCESS_WITH_INFO`, which
  `OperationResponse` cannot represent (see the existing SQLExecDirect item
  above).
- Expected: [SQLRowCount reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlrowcount-function?view=sql-server-ver17).
- Resolution: `OperationResponse.affected_rows` (field 9, `optional uint64`)
  carries the count; `SQLExecDirect`/`SQLExecute` cache it, a `SQL_NO_DATA`
  reply caches its explicit `0`, and a success-with-info reply caches its
  count. The non-empty-SELECT and non-query fallbacks are unchanged. Six
  captured scenarios replay green; the spec is
  `docs/test-specs/phase-1/sql-row-count.md`.
