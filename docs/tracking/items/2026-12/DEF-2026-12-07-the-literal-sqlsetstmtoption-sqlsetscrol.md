---
id: DEF-2026-12-07-the-literal-sqlsetstmtoption-sqlsetscrol
kind: def
state: resolved
status_text: resolved (2026-12-23, task sql-fetch-scroll-deferred-closeout)
title: The literal `SQLSetStmtOption`/`SQLSetScrollOptions` 2.x entrypoints are not exported
date: 2026-12-07
track: odbc
order: 268
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLFetchScroll, SQLExtendedFetch
- Found by: architect, while writing ADR 0010 (`9-scroll-fetch-adr`)
- Observed: the Driver Manager maps a 2.x `SQLSetStmtOption` call to
  `SQLSetStmtAttr` with the option value passed through, so `SQLSetStmtAttr`
  accepts the ODBC 2.x `SQL_ROWSET_SIZE` attribute as an alias for
  `SQL_ATTR_ROW_ARRAY_SIZE`. The literal `SQLSetStmtOption` and
  `SQLSetScrollOptions` entrypoints are not exported, so a direct-FFI 2.x
  caller must use `SQLSetStmtAttr` (with either name).
- Expected: [SQLSetStmtOption
  Mapping](https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/sqlsetstmtoption-mapping?view=sql-server-ver17)
  and [SQLExtendedFetch
  Comments](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlextendedfetch-function?view=sql-server-ver17).
- Needed: only if a direct-FFI 2.x caller needs the literal entrypoints; the
  mapped path is the supported one.
- Resolved (2026-12-23, sql-fetch-scroll-deferred-closeout): accepted by
  design; the mapped Driver Manager path (`SQLSetStmtOption` ->
  `SQLSetStmtAttr` with `SQL_ROWSET_SIZE` aliased to
  `SQL_ATTR_ROW_ARRAY_SIZE`) is the supported one, and the literal
  `SQLSetStmtOption`/`SQLSetScrollOptions` entrypoints stay unexported.
