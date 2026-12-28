---
id: DEF-2026-12-08-sqlsrv32-accepts-native-keyset-dynamic-c
kind: def
state: resolved
status_text: resolved (2026-12-23, task sql-fetch-scroll-deferred-closeout)
title: SQLSRV32 accepts native keyset/dynamic cursors, concurrency, bookmarks, and sensitivity
date: 2026-12-08
track: odbc
order: 221
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLFetchScroll, SQLExtendedFetch
- Found by: tester, while capturing Phase 9 (`9-scroll-fetch-spec`)
- Observed: SQLSRV32 accepts `SQL_CURSOR_KEYSET_DRIVEN`/`SQL_CURSOR_DYNAMIC`,
  `SQL_CONCUR_VALUES`/`SQL_CONCUR_LOCK`, `SQL_UB_VARIABLE`, and both
  sensitivity values natively, and reads `SQL_ATTR_CURSOR_TYPE` back as 1
  (keyset-driven) after `SQL_SCROLLABLE` and 0 (forward-only) after
  `SQL_NONSCROLLABLE`. Flex supports only the read-only insensitive
  static cursor, so it substitutes with `01S02` or returns `HYC00` as ADR 0010
  requires (see the earlier keyset/dynamic, bookmark, and sensitive/updatable
  entries). The `set_cursor_scrollable_consistency` capture matches only the
  call return codes, so that scenario replays green; the keyset/dynamic,
  concurrency, bookmark, and sensitive scenarios remain `PENDING_REPLAY`.
- Expected: [SQL_ATTR_CURSOR_TYPE](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetstmtattr-function?view=sql-server-ver17).
- Needed: the keyset/dynamic and updatable-cursor designs recorded above.
- Resolved (2026-12-23, sql-fetch-scroll-deferred-closeout): ADR 0041
  (Proposed) now decides the capability-gated keyset/dynamic/mixed
  live-cursor design and is not yet implemented; the no-live behavior remains
  the ADR 0010 substitution (static or forward-only with `01S02`) and `HYC00`
  for `SQL_SENSITIVITY_SENSITIVE`, so the no-live capture deviation stands and
  the keyset/dynamic, concurrency, and sensitivity scenarios stay
  `PENDING_REPLAY` (`set_cursor_scrollable_consistency` replays green).
