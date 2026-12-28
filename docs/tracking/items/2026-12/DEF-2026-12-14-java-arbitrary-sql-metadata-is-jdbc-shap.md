---
id: DEF-2026-12-14-java-arbitrary-sql-metadata-is-jdbc-shap
kind: def
state: resolved
status_text: resolved (2026-12-15)
title: Java arbitrary-SQL metadata is JDBC-shaped
date: 2026-12-14
track: docs
order: 107
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: docs
- Found by: architect, while `java-h2-arbitrary-sql`
- Observed: a catalog-miss query now executes on H2 and describes its result
  from `java.sql.ResultSetMetaData`, because the checked-in catalog cannot
  enumerate arbitrary SQL. H2's shapes differ from the SQL Server captures for
  the same logical types (for example `INTEGER` `getPrecision` is 32 and
  `SMALLINT` 16, where the ODBC display sizes are 10 and 5). None of this is a
  `HYC00` reject: the text reaches H2.
- Scope decision: the catalog stays authoritative for every recognized fixture
  query and every catalog/metadata operation; only the arbitrary fallback is
  JDBC-described. This narrows ADR 0015 §2's blanket "does not derive metadata
  from JDBC" sentence without editing the ADR, per the
  `java-h2-arbitrary-sql` task goal.
- Resolved (2026-12-15, task `2-sql-date-time-result-cells`): `DATE`/`TIME`
  result cells now cross the wire (`Value.date` 8 / `Value.time` 9, type codes
  91/92), and the Java H2 fallback maps JDBC `DATE`/`TIME` to 91/92 with the
  `TIME` fractional seconds preserved.
- Resolved (2026-12-15, task `java-h2-metadata-shapes`): the arbitrary
  fallback now maps the JDBC type, precision, and scale to the ODBC concise
  type, column size, and decimal digits per
  `docs/test-specs/phase-0/java-h2-metadata-shapes.md`, so the host derives
  the SQL Server descriptor shapes (INTEGER 10/11, SMALLINT 5/6, BIGINT
  19/20, FLOAT/DOUBLE 6/53/24, and the TIME/TIMESTAMP sizes with fractional
  seconds). The checked-in catalog remains authoritative for recognized
  fixtures.
- Needed: none.
