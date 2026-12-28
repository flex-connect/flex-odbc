---
id: DEF-2026-12-15-java-h2-signed-tinyint-keeps-the-sql-sma
kind: def
state: resolved
status_text: resolved (2026-12-22, task java-signed-tinyint)
title: Java H2 signed TINYINT keeps the SQL_SMALLINT shape
date: 2026-12-15
track: docs
order: 89
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: docs
- Task: java-signed-tinyint
- Found by: architect, while `java-h2-metadata-shapes`
- Observed: H2 `TINYINT` is signed (-128..127), while the host validates a
  `SQL_TINYINT` (-6) cell as 0..=255 (`sdk/src/odbc/convert/value.rs`). The
  arbitrary fallback therefore maps JDBC `TINYINT` to `SQL_SMALLINT` (5) with
  column size 5, so negative values do not fail `HY000`.
- Expected: ODBC's `SQL_TINYINT` is the concise type for a byte; the host's
  unsigned range check is the constraint.
- Needed: if an H2 signed `TINYINT` should describe as `SQL_TINYINT` (-6, size
  3), the host range check must accept the signed range first. That is a host
  change outside the sample-only task.
- Resolved: the host `integer_in_range` accepts the union of the reference's
  signed and unsigned `SQL_TINYINT` ranges (`-128..=255`) for cells and bound
  parameters (`sdk/src/odbc/convert/value.rs`), and the Java H2 arbitrary
  fallback maps JDBC `TINYINT` to `SQL_TINYINT` (-6), size 3, decimal digits 0
  (`samples/java-sample/.../H2Backend.java`); covered by
  `tinyint_cell_accepts_the_reference_range`,
  `tinyint_parameter_accepts_the_reference_range`,
  `tinyint_cell_converts_to_signed_targets_binary_and_text`,
  `H2MetadataShapeTest.arbitraryFallbackMapsEveryBasicTypeToItsOdbcShape`, and
  `H2QueryPathTest.arbitrarySelectMapsJdbcTypesToWireTypes`.
