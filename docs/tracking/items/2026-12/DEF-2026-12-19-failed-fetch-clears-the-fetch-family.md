---
id: DEF-2026-12-19-failed-fetch-clears-the-fetch-family
kind: def
state: resolved
status_text: resolved (2026-12-19, failed-fetch-fetch-family)
title: A failed fetch clears the fetch family
date: 2026-12-19
track: odbc
order: 48
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLFetch / SQLExtendedFetch
- Found by: reviewer, while `11-stmt-state-conformance` (scenario 8).
- Observed: `fetch_rowset` (`sdk/src/odbc/ffi/statement/fetch.rs`) sets
  `FetchMode::None` on `SQL_ERROR`, so a failed `SQLFetch` after a successful
  one lets `SQLExtendedFetch` proceed. The task goal item 8 and scenario 8 pin
  this behavior.
- Expected: the reference's `HY010` mixing rule applies once either family was
  called, before `SQLFreeStmt(SQL_CLOSE)`; a failed call still counts as called.
- Needed: decide whether to keep the task-goal behavior (documented deviation)
  or set the fetch mode on the first call regardless of success; update the
  spec/test if changed.
- Resolved: task `failed-fetch-fetch-family`: `fetch_rowset` records the fetch
  family on `SQL_ERROR` as well as success/`SQL_NO_DATA`, so the other family
  is `HY010` until `SQLFreeStmt(SQL_CLOSE)`; scenario 8
  (`failed_fetch_still_sets_the_fetch_family`) and the phase-11 spec pin the
  reference rule, and the sdk unit test covers both directions and close.
