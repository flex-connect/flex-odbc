---
id: DEF-2026-12-14-java-csv-evaluator-does-not-serve-the-fi
kind: def
state: resolved
status_text: resolved (2026-12-14, java-backend-rename)
title: Java CSV evaluator does not serve the five extended query cases
date: 2026-12-14
track: docs
order: 104
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: docs
- Found by: architect, while `java-query-fixture-coverage`
- Observed: the five new `QueryCatalog` kinds (`empty_result`, `many_rows`,
  `scalar_edge_values`, `unicode_wchar`, `wide_text`) were served by `H2Backend`
  only; `QueryEvaluator`'s default arm returned zero rows for them, so the
  optional CSV backend answered the five cases with an empty (or mismatched)
  result. The shipped default and every required/local tier used H2.
- Resolution: `java-backend-rename` removes `CsvBackend`, its `QueryEvaluator`,
  and the `csv` selector value. H2 is the only Java backend, so it is the only
  path for every query case; no CSV row models are needed.
