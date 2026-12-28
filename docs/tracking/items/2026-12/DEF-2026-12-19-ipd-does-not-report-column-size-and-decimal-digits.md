---
id: DEF-2026-12-19-ipd-does-not-report-column-size-and-decimal-digits
kind: def
state: resolved
status_text: resolved (2026-12-20, ipd-column-size-decimal-digits)
title: The IPD does not report `ColumnSize`/`DecimalDigits` as `SQL_DESC_LENGTH`/`SQL_DESC_PRECISION`
date: 2026-12-19
track: odbc
order: 43
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLBindParameter
- Found by: reviewer, while `3-sql-bind-parameter-apd-datetime-fields`.
- Observed: `binding_numeric` (`sdk/src/odbc/descriptor/record.rs`) for the IPD
  reports `SQL_DESC_PARAMETER_TYPE`, `SQL_DESC_CONCISE_TYPE`, `SQL_DESC_TYPE`,
  and `SQL_DESC_DATETIME_INTERVAL_CODE`, but not `SQL_DESC_LENGTH` or
  `SQL_DESC_PRECISION`; `SQLGetDescField` on the IPD returns 0 instead of the
  binding's `ColumnSize`/`DecimalDigits` for datetime parameters (and the same
  for the other mapped types).
- Expected: the SQLBindParameter reference's ColumnSize/DecimalDigits bullets
  set `SQL_DESC_LENGTH` (character, binary, and concise datetime/interval
  types) or `SQL_DESC_PRECISION` (numeric, time/timestamp, and seconds-bearing
  interval types) on the IPD; `SQLGetDescField` should report the binding's
  `ColumnSize`/`DecimalDigits` there.
- Needed: add the IPD `SQL_DESC_LENGTH`/`SQL_DESC_PRECISION` arms from
  `parameter.column_size`/`decimal_digits` (and the APD equivalents the
  reference assigns), with tests; separate fix PR per D4.
- Resolved: task `ipd-column-size-decimal-digits`: the IPD arm of
  `binding_numeric` (`sdk/src/odbc/descriptor/record.rs`) maps `ColumnSize` to
  `SQL_DESC_LENGTH` for character, binary, and concise datetime/interval types
  and to `SQL_DESC_PRECISION` for the five numeric types, and maps
  `DecimalDigits` to `SQL_DESC_PRECISION` for time/timestamp and
  seconds-bearing interval types and to `SQL_DESC_SCALE` for
  `SQL_NUMERIC`/`SQL_DECIMAL`; the APD binding is unchanged. The consistency
  check's `declared_precision`/`declared_scale`
  (`sdk/src/odbc/descriptor/mod.rs`) use the mapped IPD fields. The unit tests
  `ipd_reports_column_size_and_decimal_digits_for_mapped_types`,
  `apd_binding_does_not_map_column_size_or_decimal_digits`, and
  `ipd_binding_consistency_check_uses_the_mapped_precision_and_scale` and the
  folded ABI assertions in `datetime_descriptor_fields_through_the_dll` pin it.
