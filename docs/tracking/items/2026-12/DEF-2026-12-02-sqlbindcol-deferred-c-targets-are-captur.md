---
id: DEF-2026-12-02-sqlbindcol-deferred-c-targets-are-captur
kind: def
state: resolved
status_text: resolved
title: SQLBindCol deferred C targets are captured only at bind time
date: 2026-12-02
track: odbc
order: 369
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLBindCol
- Found by: tester, while capturing `SQLBindCol` (Phase 2)
- Observed: `bind_col_deferred_c_types` shows SQL Server accepts
  `SQL_C_DEFAULT`, `SQL_C_BINARY`, `SQL_C_NUMERIC`, `SQL_C_GUID`, and
  `SQL_C_INTERVAL_YEAR` on an INTEGER column. No fetch follows them, and their
  conversions are not implemented in the host.
- Expected: [SQLBindCol
  reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlbindcol-function?view=sql-server-ver17)
  and the C data-type appendices.
- Resolved (2026-12-11): the remaining SQL-to-C targets landed, so the bound
  fetch now converts `SQL_C_DEFAULT` (the appendix default for the column's
  type), `SQL_C_BINARY`, `SQL_C_NUMERIC`/`SQL_NUMERIC_STRUCT`, `SQL_C_GUID`,
  every `SQL_C_INTERVAL_*`/`SQL_INTERVAL_STRUCT`, character-to-numeric and
  character-to-temporal parsing, and numeric/temporal/binary/GUID-to-character
  rendering through the shared conversion matrix. The fetch conversions are
  captured by the `bind_col_*` scenarios in
  `docs/test-specs/phase-2/sql-get-data-c-data-types.md`.
