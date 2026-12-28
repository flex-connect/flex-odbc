---
id: DEF-2026-12-11-exact-numeric-to-a-single-field-interval
kind: def
state: resolved
status_text: superseded (2026-12-15 policy: HYC00)
title: Exact numeric to a single-field interval C type is 07006
date: 2026-12-11
track: odbc
order: 146
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLGetData
- Superseded (2026-12-15): interval conversions are character-only; an exact
  numeric source to a single-field interval C target is now SQL_ERROR/`HYC00`
  with no output (see the 2026-12-15 entry above). The 2026-12-12 resolution
  below is retained as history.
- Found by: reviewer, while reviewing the remaining SQL-to-C targets (Phase 2)
- Observed: an exact numeric source to a single-field `SQL_C_INTERVAL_*` target
  returns `07006`.
- Expected: the SQL-to-C Numeric table defines the conversion with `22015` for
  leading-field loss and `01S07` for fractional truncation.
- Needed: implement the conversion; no captured scenario exercises it.
- Resolved (2026-12-12, task `2-exact-numeric-interval-22015`): `numeric_to_fixed`
  in `sdk/src/odbc/convert/interval.rs` converts `SqlValue::Integer` and
  `SqlValue::Decimal` to the six single-field interval targets. The magnitude is
  the source's absolute value in `i128` truncated toward zero (so `i64::MIN` is
  safe); a whole magnitude of 0 through 99 fits the default leading precision 2
  and 100 or more is `22015`, taking precedence over `01S07`. `SECOND` keeps the
  first six fractional digits as nanoseconds; every other single-field target
  discards a nonzero fraction with `01S07`. A negative source with a nonzero
  leading-field magnitude sets the sign byte. Multi-field targets stay `07006`
  (frozen 2026-12-15, task `2-sql-multifield-interval-targets`: the SQL to C:
  Numeric multi-field row lists only "Whole part of number truncated" with
  `22015` and no success outcome, so there is no defined scalar-to-field
  decomposition; `SQL_C_INTERVAL_MINUTE_TO_SECOND` is absent from the table
  entirely — see the "Exact numeric source → multi-field interval C targets"
  section of `docs/test-specs/phase-2/sql-get-data-c-data-types.md`);
  `SqlValue::Double`, and the
  bit, timestamp, and binary sources stay `07006`; character interval literals
  keep the existing parser and `22018`. The `convert_interval` dispatch in
  `sdk/src/odbc/convert/to_c.rs` routes the two exact numeric variants. SQL
  Server has no interval column, so the reference-only unit-test contract in the
  "Exact numeric source → single-field interval C targets (Phase 2, host-local)"
  section of `docs/test-specs/phase-2/sql-get-data-c-data-types.md` is the whole
  oracle: nine `#[test]` cases in the `interval.rs` `mod tests`, with no
  scenario, baseline, or replay change.
