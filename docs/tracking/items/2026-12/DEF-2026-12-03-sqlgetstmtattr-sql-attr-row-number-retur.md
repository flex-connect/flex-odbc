---
id: DEF-2026-12-03-sqlgetstmtattr-sql-attr-row-number-retur
kind: def
state: resolved
status_text: resolved (reference-derived)
title: SQLGetStmtAttr SQL_ATTR_ROW_NUMBER returns 0 where the reference returns 24000
date: 2026-12-03
track: odbc
order: 347
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLSetStmtAttr, SQLGetStmtAttr, SQLSetConnectAttr, SQLGetConnectAttr
- Found by: reviewer, while reviewing the docs refresh (#86)
- Observed: `SQLGetStmtAttr(SQL_ATTR_ROW_NUMBER)` returned `SQL_SUCCESS` with 0
  when no row is positioned (no cursor open, or the cursor is before the start
  or past the end of the result set).
- Resolved (task `5-row-number-24000`): the reference is explicit, so no SQL
  Server capture was needed. `Statement::row_number` now reports the positioned
  row only, and the shared ANSI/wide get body returns `SQL_ERROR`/`24000` when
  no row is positioned. Spec:
  `docs/test-specs/phase-5/sql-get-stmt-attr.md`; the SDK and ABI conformance
  tests cover the seven states.
- Residual: `.claude/rules/odbc-behavior.md` still says
  `SQL_ATTR_ROW_NUMBER` "reports the current row or 0 before a row is
  positioned"; the sensitive-file guard denies that documentation write (see
  the entry below). No code change.
