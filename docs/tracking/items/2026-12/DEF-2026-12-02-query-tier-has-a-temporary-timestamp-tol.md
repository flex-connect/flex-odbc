---
id: DEF-2026-12-02-query-tier-has-a-temporary-timestamp-tol
kind: def
state: resolved
status_text: resolved
title: Query tier has a temporary timestamp tolerance
date: 2026-12-02
track: odbc
order: 385
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLGetData
- Found by: coder, while implementing the `SQLGetData` C target types (Phase 2)
- Observed: the checked-in `query-baselines.json` timestamps were captured
  through .NET formatting (`YYYY-MM-DDTHH:MM:SSZ`), while the host now returns
  canonical ODBC text (`YYYY-MM-DD HH:MM:SS[.f...]`) for `SQL_C_CHAR`.
  `test-harness/src/query_baselines.rs::cells_equal` temporarily compares the
  two forms by timestamp component.
- Expected: the query oracle is re-captured through `SQLGetData(SQL_C_CHAR)`,
  which also turns BIT cells into `"0"`/`"1"` and timestamps into the canonical
  form.
- Needed: remove the temporary tolerance in the oracle-migration commit.
- Resolved: the `queries` command now captures through the raw ODBC API
  (`SQLGetData(SQL_C_CHAR)` part reads); the timestamps are canonical, BIT cells
  are `"0"`/`"1"`, and `cells_equal`'s timestamp tolerance was removed.
