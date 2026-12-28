---
id: DEF-2026-12-08-sqlgetinfo-cursor-values-are-sql-server
kind: def
state: resolved
status_text: resolved (2026-12-23, static-cursor-self-update-detection)
title: `SQLGetInfo` cursor values are SQL Server's capabilities, not the ADR's
date: 2026-12-08
track: odbc
order: 223
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLFetchScroll, SQLExtendedFetch
- Found by: tester, while capturing Phase 9 (`9-scroll-fetch-spec`)
- Observed: SQLSRV32 reports its own `SQL_SCROLL_OPTIONS` (23),
  `SQL_SCROLL_CONCURRENCY` (15), `SQL_FETCH_DIRECTION` (191),
  `SQL_STATIC_SENSITIVITY` (10517887), nonzero keyset/dynamic attribute
  masks, and `SQL_CB_CLOSE` (1) for commit/rollback. ADR 0010 section 8 makes
  flex report the connected sidecar's capability-gated values. The four
  `get_info_*` scenarios match only the call return codes, so they replay
  green; the value deviation is recorded here.
- Expected: [SQLGetInfo](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetinfo-function?view=sql-server-ver17)
  and ADR 0010 section 8.
- Needed: nothing; the Phase 9 `SQLGetInfo` implementation reports ADR 0010
  section 8 values and the capture stays the documented deviation.
- Resolved (2026-12-23, static-cursor-self-update-detection): `SQL_STATIC_SENSITIVITY` reports `SQL_SS_UPDATES | SQL_SS_DELETIONS` and `SQL_ROW_UPDATES` reports `"Y"` when the sidecar advertises static cursors and positioned updates (0/`"N"` otherwise), and the cursor attribute masks are gated on `supports_static_cursor && supports_set_pos`; the SQL Server capture remains a documented deviation.
