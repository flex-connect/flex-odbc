---
id: DEF-2026-12-15-exact-numeric-to-single-field-interval-c
kind: def
state: resolved
status_text: resolved
title: Exact numeric to single-field interval C targets is declined by policy (HYC00)
date: 2026-12-15
track: odbc
order: 97
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLGetData
- Found by: architect, while settling the `SQLGetData` exact-numeric-to-interval
  pair (Phase 2, host-local); project-owner policy.
- Observed: the SQL to C: Numeric table defines a supported conversion from the
  exact numeric SQL types (`SQL_DECIMAL`, `SQL_NUMERIC`, `SQL_TINYINT`,
  `SQL_SMALLINT`, `SQL_INTEGER`, `SQL_BIGINT`) to the six single-field interval C
  targets (`SQL_C_INTERVAL_YEAR`, `_MONTH`, `_DAY`, `_HOUR`, `_MINUTE`,
  `_SECOND`), with `01S07` for fractional truncation and `22015` for
  leading-field loss.
- Expected: flex-odbc declines the conversion in every form by policy
  (2026-12-15): interval conversions are character-only, so each of the six
  single-field targets returns SQL_ERROR/`HYC00` with no output-buffer or
  indicator write for any exact numeric source. The `HYC00` SQLSTATE definition
  is qualified to "the SQL data type of the column was mapped to a
  driver-specific SQL data type", so this is a documented policy deviation, not
  a reference-mandated outcome. NULL handling and every other source family are
  unchanged: approximate (`SQL_REAL`/`SQL_FLOAT`/`SQL_DOUBLE`), bit, timestamp,
  and binary sources stay `07006`; character interval literals keep the existing
  parser (`22018` failures) and are the only supported interval conversion.
- Needed: the host-local unit-test contract is the whole oracle. This supersedes
  the 2026-12-12 resolution (task `2-exact-numeric-interval-22015`) that had
  implemented `numeric_to_fixed` with success/`22015`/`01S07`. SQL Server has no
  interval column, so no scenario, capture, baseline, CSV, `REQUIRED_SCENARIOS`,
  or replay entry changes; see the "Exact numeric source → single-field interval
  C targets (Phase 2, host-local)" section of
  `docs/test-specs/phase-2/sql-get-data-c-data-types.md`.
