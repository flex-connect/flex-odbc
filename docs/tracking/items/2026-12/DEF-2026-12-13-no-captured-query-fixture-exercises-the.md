---
id: DEF-2026-12-13-no-captured-query-fixture-exercises-the
kind: def
state: resolved
status_text: resolved (2026-12-15, task `0-query-fixture-parameter-case`)
title: No captured query fixture exercises the v2 `parameters` path
date: 2026-12-13
track: cross-cutting
order: 113
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: cross-cutting
- Found by: tester, while `0-query-fixture-cases`
- Observed: `test-data/expected/query-baselines.json` is now `schemaVersion: 2`
  and the loader/runner accept a case-level `parameters` array, but none of the
  eight checked-in cases carries one; only the inline `query_fixture_schema`
  tests exercise the parse path. The matrix (`country_revenue`,
  `customer_types`, `order_types`, `scalar_edge_values`, `wide_text`,
  `unicode_wchar`, `many_rows`, `empty_result`) covers `readAs`, typed
  metadata, NULL cells, a part read, and pagination, not binding.
- Expected: this is a deliberate scope cut for the fixture slice, not a
  behavior gap. The binding path is covered by the parameter tier
  (`test-data/expected/parameter-baselines.json`) for the functions it names;
  the query fixture's own `parameters` field has no capture.
- Resolution: task `0-query-fixture-parameter-case` adds `customer_lookup_by_id`
  (`select name from customers where customer_id = ?`) with one `# parameters:`
  input binding captured through `SQLBindParameter` + `SQLExecDirect`, and the
  capture tool now emits the case-level `parameters` array into
  `query-baselines.json`. The mock's existing parameterized fallback and the Java
  sample's `QueryCatalog.BY_ID_PREFIX` serve the case, so no host, mock, proto,
  or sample change was needed.
