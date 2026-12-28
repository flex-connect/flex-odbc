---
id: DEF-2026-12-01-query-tier-and-csv-backend-are-the-next
kind: def
state: resolved
status_text: resolved
title: Query tier and CSV backend are the next Phase 2 work
date: 2026-12-01
track: odbc
order: 398
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLGetData
- Found by: coder, while implementing `SQLGetData` (Phase 2)
- Observed: `SQLGetData` now retrieves buffered cells, but the harness query
  fixtures (`query_cases()`/`compare_page()`) were not driven against
  implementations, and no sample backend read the fixture CSVs.
- Expected: the query tier compares full result pages against
  `test-data/expected/*.csv`, and a CSV-backed sample proves the
  execute/fetch/get-data path end to end.
- Resolution: the Rust, C#, and Java samples now load `customers.csv` and
  `orders.csv` from `FLEX_ODBC_SAMPLE_DATA`, and the harness `--queries` tier
  drives `query_cases()` through execute → fetch → `SQLGetData` and compares
  the rows with `query-baselines.json` (the CSVs are generated human-readable
  views). The same cases run against the mock in `test-harness/tests`. The mock
  hard-codes the captured rows; the SDK query tier is the drift guard.
  `SQLBindCol` and other target types remain separate work.
