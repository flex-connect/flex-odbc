---
id: DEF-2026-12-08-sqlextendedfetch-does-not-alias-sql-attr
kind: def
state: resolved
status_text: resolved (2026-12-23, task sql-fetch-scroll-deferred-closeout)
title: `SQLExtendedFetch` does not alias `SQL_ATTR_ROW_ARRAY_SIZE`
date: 2026-12-08
track: odbc
order: 224
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLFetchScroll, SQLExtendedFetch
- Found by: tester, while capturing Phase 9 (`9-scroll-fetch-spec`)
- Observed: SQLSRV32 keeps `SQL_ROWSET_SIZE` separate from
  `SQL_ATTR_ROW_ARRAY_SIZE`, so `extended_fetch_ard_array_size` fetches one row
  (`rowCount` 1) when the application set only the 3.x array size. ADR 0010
  decision 7 aliases the two onto one ARD header, so flex fetches two rows.
  The scenario is a permanent `PENDING_REPLAY` capture deviation.
- Expected: [SQLExtendedFetch rowset
  size](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlextendedfetch-function?view=sql-server-ver17)
  and ADR 0010 decision 7.
- Needed: nothing for the ADR model; the capture is the documented deviation.
- Resolved (2026-12-23, sql-fetch-scroll-deferred-closeout): accepted as a
  permanent documented capture deviation; `SQLExtendedFetch` uses the shared
  ARD header per ADR 0010 decision 7, and `extended_fetch_ard_array_size`
  stays `PENDING_REPLAY`.
