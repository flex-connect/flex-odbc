---
id: DEF-2026-12-08-sqlsrv32-applies-the-bind-offset-on-sqle
kind: def
state: resolved
status_text: resolved (2026-12-23, task sql-fetch-scroll-deferred-closeout)
title: SQLSRV32 applies the bind offset on `SQLExtendedFetch`
date: 2026-12-08
track: odbc
order: 225
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLFetchScroll, SQLExtendedFetch
- Found by: tester, while capturing Phase 9 (`9-scroll-fetch-spec`)
- Observed: SQLSRV32 applies `SQL_ATTR_ROW_BIND_OFFSET_PTR` to
  `SQLExtendedFetch` data and indicator pointers, so
  `extended_fetch_bind_offset_ignored` captures the bound id at pointer + 4.
  The reference says `SQLExtendedFetch` does not support binding offsets; flex
  writes `customer_id` 1 at the binding pointer. The scenario is a permanent
  `PENDING_REPLAY` capture deviation.
- Expected: [SQLExtendedFetch
  Comments](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlextendedfetch-function?view=sql-server-ver17).
- Needed: nothing; flex follows the reference.
- Resolved (2026-12-23, sql-fetch-scroll-deferred-closeout): accepted as a
  permanent documented capture deviation; the host ignores
  `SQL_ATTR_ROW_BIND_OFFSET_PTR` on `SQLExtendedFetch` per the reference, and
  `extended_fetch_bind_offset_ignored` stays `PENDING_REPLAY`.
