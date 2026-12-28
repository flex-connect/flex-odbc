---
id: DEF-2026-12-08-sqlsrv32-leaves-the-rows-fetched-count-a
kind: def
state: resolved
status_text: resolved (2026-12-23, task sql-fetch-scroll-deferred-closeout)
title: SQLSRV32 leaves the rows-fetched count at its last value on `SQL_NO_DATA`
date: 2026-12-08
track: odbc
order: 219
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLFetchScroll, SQLExtendedFetch
- Found by: tester, while capturing Phase 9 (`9-scroll-fetch-spec`)
- Observed: after a successful two-row fetch, a following `SQLFetchScroll`
  that reaches the end returns `SQL_NO_DATA` but SQLSRV32 leaves
  `SQL_ATTR_ROWS_FETCHED_PTR` at 2. The reference says it receives 0. The host
  follows the reference (`fetch_scroll_rows_fetched_zero_no_data`).
- Expected: [SQLFetchScroll](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlfetchscroll-function?view=sql-server-ver17)
  (`SQL_NO_DATA` sets the rows-fetched count to 0).
- Needed: nothing; the capture is the documented deviation and the scenario is
  a permanent `PENDING_REPLAY` entry.
- Resolved (2026-12-23, sql-fetch-scroll-deferred-closeout): accepted as a
  permanent documented capture deviation; the host sets
  `SQL_ATTR_ROWS_FETCHED_PTR` to 0 on `SQL_NO_DATA` per the reference, and
  `fetch_scroll_rows_fetched_zero_no_data` stays `PENDING_REPLAY`.
