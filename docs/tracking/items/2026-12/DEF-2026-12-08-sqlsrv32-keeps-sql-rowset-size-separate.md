---
id: DEF-2026-12-08-sqlsrv32-keeps-sql-rowset-size-separate
kind: def
state: resolved
status_text: resolved (2026-12-23, task sql-fetch-scroll-deferred-closeout)
title: SQLSRV32 keeps `SQL_ROWSET_SIZE` separate from `SQL_ATTR_ROW_ARRAY_SIZE`
date: 2026-12-08
track: odbc
order: 222
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLFetchScroll, SQLExtendedFetch
- Found by: tester, while capturing Phase 9 (`9-scroll-fetch-spec`)
- Observed: setting the ODBC 2.x `SQL_ROWSET_SIZE` does not change
  `SQL_ATTR_ROW_ARRAY_SIZE` in SQLSRV32. ADR 0010 decision 7 aliases the two
  onto the same ARD header, so a direct-FFI 2.x caller sees the alias
  (`rows_size_alias`). The capture matches only the call return codes, so the
  scenario replays green; the value deviation is recorded here.
- Expected: [SQLSetStmtAttr](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetstmtattr-function?view=sql-server-ver17)
  and [SQLExtendedFetch](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlextendedfetch-function?view=sql-server-ver17).
- Needed: nothing for the ADR model; the capture is the documented deviation.
- Resolved (2026-12-23, sql-fetch-scroll-deferred-closeout): accepted as a
  permanent documented deviation; the host aliases `SQL_ROWSET_SIZE` onto
  `SQL_ATTR_ROW_ARRAY_SIZE` per ADR 0010 decision 7, `rows_size_alias` replays
  green (return-only), and the value deviation stands.
