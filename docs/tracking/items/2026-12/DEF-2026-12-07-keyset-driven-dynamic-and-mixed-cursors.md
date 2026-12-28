---
id: DEF-2026-12-07-keyset-driven-dynamic-and-mixed-cursors
kind: def
state: resolved
status_text: resolved (2026-12-23, task scrollable-cursor-concurrency-adr)
title: Keyset-driven, dynamic, and mixed cursors are out of v1
date: 2026-12-07
track: odbc
order: 262
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLFetchScroll, SQLExtendedFetch
- Found by: architect, while writing ADR 0010 (`9-scroll-fetch-adr`)
- Observed: the ADR supports forward-only and static/insensitive cursors only.
  Keyset-driven, dynamic, and mixed cursors need row identity or row versions,
  delete/update detection, and a live re-fetch contract that neither the wire
  nor the CSV samples have. A keyset or dynamic request is substituted with a
  static cursor and `01S02`.
- Expected: [Scrollable Cursor
  Types](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/scrollable-cursor-types?view=sql-server-ver17)
  and [SQL_ATTR_CURSOR_TYPE](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetstmtattr-function?view=sql-server-ver17).
- Needed: a later ADR that adds row identity/version and change detection to
  the wire.
- Resolved: ADR 0041 (`docs/adr/0041-scrollable-cursor-concurrency.md`) decides
  the design: additive, capability-gated (`supports_live_cursors`, hello
  request 19 / response 26, requires `supports_static_cursor = 6`; positioned
  operations remain 6 && 11) keyset-driven, mixed, and dynamic cursors with
  opaque `Row.key`/`Row.version`/`Row.change`, anchor-based live fetches,
  change detection, and optimistic concurrency. Design only: implementation is
  the queued follow-up Slices 1-4 (ADR 0041 section 10), and the phase-9 spec
  carries the capability-gated expectations.
