---
id: DEF-2026-12-14-java-sample-decimal-scale-and-sql-all-ca
kind: def
state: resolved
status_text: resolved (2026-12-15, task `java-decimal-aggregate-scale`)
title: Java sample decimal scale and SQL_ALL_CATALOGS; host-normalizer hypothesis ruled out
date: 2026-12-14
track: cross-cutting
order: 109
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: cross-cutting
- Found by: tester, while pinning the remaining gaps after `java-h2-arbitrary-sql`
  (#614) and `java-catalog-identity` (#618), task `java-power-bi-gaps`.
- Observed: DirectQuery replay against the Java sidecar reported four
  `SQLGetData(SQL_C_DOUBLE)` DIFFs on C2 (`HY000` decimal scale `-1`) and one
  catalog DIFF (`SQLTablesW("%", "", "", "")` returned `SQL_NO_DATA`); see
  `docs/test-specs/phase-0/java-power-bi-gaps.md`.
- Diagnosis: the C2 type difference was initially suspected to be a host
  normalizer gap, where `SQLExecDirectW` with
  `sum({ fn convert("quantity", SQL_FLOAT) })` would forward the nested escape
  unchanged. That is not the behavior on this branch:
  `sdk/src/odbc/sql_normalize/mappings.rs` maps `fn convert(expr, sql_float)`
  to `CAST(expr AS DOUBLE PRECISION)` recursively, and H2's `SUM` over that
  expression returns a `DECIMAL` column with `decimal_digits` 0 and a value
  scale of `-1`. The sample's decimal normalization is the fix.
- Decision: no host change and no lane-1 host-normalizer task. The sample
  normalizes every decimal cell to its column's `decimal_digits`, its
  `TableCatalog` returns the SQL_ALL_CATALOGS row, and the DirectQuery fixture
  unasserts the parameter-dependent `349-fetch` tail. No item is deferred.
- Resolved: `java-decimal-aggregate-scale` (`feat/java-decimal-aggregate-scale`).
  Rescaling each cell to the column's metadata digits alone did not cover a
  fractional aggregate: H2 reports `SUM` over a `DECIMAL(10,2)` column with
  scale 0, and `850.25` then fails the exact rescale. The arbitrary-SQL path
  now derives the DECIMAL digits from the values' actual scale before any cell
  is emitted (only a value with scale above 38 stays a sample error). See
  `docs/test-specs/phase-0/java-power-bi-gaps.md`.
