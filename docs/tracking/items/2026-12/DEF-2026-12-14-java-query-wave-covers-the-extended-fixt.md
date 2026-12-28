---
id: DEF-2026-12-14-java-query-wave-covers-the-extended-fixt
kind: def
state: resolved
status_text: resolved (2026-12-14, `java-strict-acceptance`)
title: Java query wave covers the extended fixture locally; the required CI bar stays pinned
date: 2026-12-14
track: docs
order: 103
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: docs
- Found by: architect, while `java-query-fixture-coverage`
- Observed: the Java sample's `QueryCatalog` now answers all eight checked-in
  query cases and `scripts/test.ps1` passes all eight to the local
  `replay-java`/`lifecycle-java` query waves. The required `samples_java`
  sample-conformance job still pins
  `case: country_revenue,customer_types,order_types` in
  `.github/workflows/ci.yml`, so CI does not yet run `empty_result`,
  `many_rows`, `scalar_edge_values`, `unicode_wchar`, or `wide_text` against the
  Java sidecar.
- Expected: the Java epic's `java-strict-acceptance` slice removes the pinned
  `case:` list so the required job runs the full extended fixture (ADR 0015
  §1/§8).
- Resolution: `java-strict-acceptance` drops the `case:` pin, adds the
  harness's `--strict-acceptance` modifier (derived lifecycle/replay/query/
  parameter counts, no literal count), wires it through
  `scripts/sample-conformance.ps1 -StrictAcceptance` and the required Java
  job, and adds the empty `JAVA_PENDING` visibility list with coverage tests.
