---
id: DEF-2026-12-07-the-sidecar-static-snapshot-is-not-relea
kind: def
state: resolved
status_text: resolved (2026-12-11, task `2-sql-close-cursor-release-sidecar`)
title: The sidecar static snapshot is not released on cursor close
date: 2026-12-07
track: odbc
order: 267
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLFetchScroll, SQLExtendedFetch
- Found by: architect, while writing ADR 0010 (`9-scroll-fetch-adr`)
- Observed: `SQLCloseCursor` and `SQLFreeStmt(SQL_CLOSE)` stay host-local (D19)
  and send nothing, so a static snapshot survives until the next execute or
  prepare, or until `free_stmt`/`free_connect`/`free_env`. At most one snapshot
  exists per statement, so the retention is bounded.
- Expected: [SQLCloseCursor](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlclosecursor-function?view=sql-server-ver17).
- Needed: a close-cursor wire message if a real backend holds a server-side
  resource that must be released eagerly; this is the same follow-up as the
  existing sidecar cursor-state item.
- Resolved (2026-12-11, task `2-sql-close-cursor-release-sidecar`): the
  `free_cursor` close message releases the static snapshot (and the pending
  page, catalog cursor, and active-cursor slot) on both close paths.
