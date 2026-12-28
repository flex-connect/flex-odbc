---
id: DEF-2026-12-08-block-sqlgetdata-on-a-scrollable-rowset
kind: def
state: resolved
status_text: resolved (2026-12-20, block-cursor-sqlgetdata)
title: Block `SQLGetData` on a scrollable rowset is `HYC00`
date: 2026-12-08
track: odbc
order: 220
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLFetchScroll, SQLExtendedFetch
- Found by: tester, while capturing Phase 9 (`9-scroll-fetch-spec`)
- Observed: SQLSRV32 supports block `SQLGetData` (`SQL_GD_BLOCK`) and returns
  `SQL_SUCCESS` for a scrollable cursor with a rowset size above 1. Flex keeps
  `SQL_GETDATA_EXTENSIONS` at `SQL_GD_ANY_COLUMN | SQL_GD_ANY_ORDER`, so the
  same call is `SQL_ERROR`/`HYC00` (ADR 0010 decision 5). The forward-only
  case is `HY109` in both.
- Expected: [SQLGetData](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdata-function?view=sql-server-ver17)
  and ADR 0010 decision 5.
- Needed: nothing; flex follows ADR 0010 decision 5, and the scenario stays in
  `PENDING_REPLAY` as a permanent capture deviation
  (`fetch_scroll_get_data_scrollable_rowset_two`).
- Resolution (2026-12-20, `block-cursor-sqlgetdata`): ADR 0010 decision 15
  advertises `SQL_GD_BLOCK` (`SQL_GETDATA_EXTENSIONS` = 7) and reads the
  positioned row of a scrollable block rowset; the forward-only block rowset
  stays `HY109`. `fetch_scroll_get_data_scrollable_rowset_two` and
  `fetch_scroll_static_bookmark_offset` moved to the golden replay set.
