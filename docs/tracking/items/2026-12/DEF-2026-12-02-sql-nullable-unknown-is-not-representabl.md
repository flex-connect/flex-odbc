---
id: DEF-2026-12-02-sql-nullable-unknown-is-not-representabl
kind: def
state: resolved
status_text: resolved
title: SQL_NULLABLE_UNKNOWN is not representable on the wire
date: 2026-12-02
track: odbc
order: 383
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLDescribeCol
- Found by: tester, while capturing `SQLDescribeCol` (Phase 1)
- Observed: the protocol `Column.nullable` is a `bool`, so the IRD cannot
  distinguish "known nullable" from `SQL_NULLABLE_UNKNOWN` (2) for a column whose
  nullability the driver does not know. SQL Server returns 0 or 1 for every
  captured column, so no scenario observes 2.
- Expected: the
  [SQLDescribeCol reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqldescribecol-function?view=sql-server-ver17)
  lists `SQL_NULLABLE_UNKNOWN`; a driver-side descriptor can report it when the
  source is unknown.
- Needed: no behavior change while the wire carries a bool. Extend the wire
  (or derive the value in the IRD) only if an unknown-nullability source
  appears; capture it first.
- Resolved (task `1-sql-nullable-unknown-wire`): the Java H2 arbitrary-SQL
  fallback (`ResultSetMetaData.columnNullableUnknown`) is the unknown source.
  `Column` gains the additive `optional int32 nullability = 6` with no
  `PROTOCOL_VERSION` bump; an absent field keeps the legacy `bool nullable = 5`
  meaning, so every captured column stays 0/1. The IRD carries the tri-state and
  the four readers report it verbatim. Frozen in
  `docs/test-specs/phase-1/sql-describe-col.md` (§ SQL_NULLABLE_UNKNOWN
  carriage); no capture observes 2, so no baseline changes.
