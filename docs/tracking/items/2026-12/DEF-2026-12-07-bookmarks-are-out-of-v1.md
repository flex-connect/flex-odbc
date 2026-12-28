---
id: DEF-2026-12-07-bookmarks-are-out-of-v1
kind: def
state: resolved
status_text: resolved (2026-12-12, task `9-cursor-bookmarks`)
title: Bookmarks are out of v1
date: 2026-12-07
track: odbc
order: 263
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLFetchScroll, SQLExtendedFetch
- Found by: architect, while writing ADR 0010 (`9-scroll-fetch-adr`)
- Observed: `SQL_ATTR_USE_BOOKMARKS` accepts only `SQL_UB_OFF`,
  `SQL_ATTR_FETCH_BOOKMARK_PTR` is `HYC00`, and `SQL_FETCH_BOOKMARK` is
  `HY106`. Binding column 0 remains `07006`.
- Expected: [SQLFetchScroll
  SQLSTATEs](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlfetchscroll-function?view=sql-server-ver17)
  (`HY106` for `SQL_FETCH_BOOKMARK` with `SQL_UB_OFF`).
- Resolved: ADR 0010 decision 12 enables bookmarks on a static/scrollable
  cursor with `SQL_UB_ON`/`SQL_UB_VARIABLE`, column-0 binding with
  `SQL_C_BOOKMARK`/`SQL_C_VARBOOKMARK`, `SQL_ATTR_FETCH_BOOKMARK_PTR`, and
  `SQL_FETCH_BOOKMARK`, capability-gated on a bookmark-capable sidecar. The
  bookmark capture deviations remain recorded in the 2026-12-12 entry.
