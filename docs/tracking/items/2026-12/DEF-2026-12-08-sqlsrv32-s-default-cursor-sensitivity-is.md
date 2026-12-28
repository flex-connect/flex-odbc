---
id: DEF-2026-12-08-sqlsrv32-s-default-cursor-sensitivity-is
kind: def
state: resolved
status_text: resolved (2026-12-23, task sql-fetch-scroll-deferred-closeout)
title: SQLSRV32's default cursor sensitivity is 1, the reference says 0
date: 2026-12-08
track: odbc
order: 218
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLFetchScroll, SQLExtendedFetch
- Found by: tester, while capturing Phase 9 (`9-scroll-fetch-spec`)
- Observed: `SQLGetStmtAttr(SQL_ATTR_CURSOR_SENSITIVITY)` on a fresh statement
  returns 1 (`SQL_INSENSITIVE`) from SQLSRV32. The reference's default is
  `SQL_UNSPECIFIED` (0). The host follows the reference; the capture is the
  documented deviation (`get_cursor_attrs_defaults`).
- Expected: [SQL_ATTR_CURSOR_SENSITIVITY](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetstmtattr-function?view=sql-server-ver17).
- Needed: nothing; the host behavior is correct and the scenario stays in
  `PENDING_REPLAY`.
- Resolved (2026-12-23, sql-fetch-scroll-deferred-closeout): accepted as a
  permanent documented capture deviation; the host defaults
  `SQL_ATTR_CURSOR_SENSITIVITY` to `SQL_UNSPECIFIED` (0) per the reference, and
  `get_cursor_attrs_defaults` stays `PENDING_REPLAY`.
