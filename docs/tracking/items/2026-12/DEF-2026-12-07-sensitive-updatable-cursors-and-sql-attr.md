---
id: DEF-2026-12-07-sensitive-updatable-cursors-and-sql-attr
kind: def
state: resolved
status_text: resolved (2026-12-23, task scrollable-cursor-concurrency-adr)
title: Sensitive/updatable cursors and `SQL_ATTR_SIMULATE_CURSOR` are out of v1
date: 2026-12-07
track: odbc
order: 269
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLFetchScroll, SQLExtendedFetch
- Found by: architect, while writing ADR 0010 (`9-scroll-fetch-adr`)
- Observed: the driver supports only read-only, insensitive cursors.
  `SQL_SENSITIVITY_SENSITIVE`, the updatable concurrencies
  (`SQL_CONCUR_LOCK`/`ROWVER`/`VALUES`), and `SQL_ATTR_SIMULATE_CURSOR` are
  substituted with `SQL_CONCUR_READ_ONLY`/`01S02` or rejected with `HYC00` as
  the reference allows. There is no positioned update/delete to simulate.
- Expected: [SQL_ATTR_CURSOR_SENSITIVITY and
  SQL_ATTR_SIMULATE_CURSOR](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetstmtattr-function?view=sql-server-ver17).
- Needed: an updatable-cursor design (concurrency, row identity, simulation)
  before any of these can be supported.
- Resolved: ADR 0041 (`docs/adr/0041-scrollable-cursor-concurrency.md`) decides
  the updatable/sensitive model: `SQL_SENSITIVITY_SENSITIVE`,
  `SQL_CONCUR_LOCK`/`ROWVER`/`VALUES` (native with `supports_live_cursors` +
  6 + 11, the fallback chain otherwise), host-owned
  `SQL_ATTR_SIMULATE_CURSOR` (native `SQLSetPos` with 6 + 11; no searched-SQL
  simulation), the implied-change and substitution rules, and the `SQLGetInfo`
  values; it also corrects the static+LOCK sensitivity read-back and the
  `SQL_CA1_POS_POSITION` mask. Design only: implementation is the queued
  follow-up Slices 1-4 (ADR 0041 section 10).
