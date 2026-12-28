---
id: DEF-2026-12-19-decimal-digits-validation-misses-2x-time-types
kind: def
state: resolved
status_text: resolved (2026-12-20, decimal-digits-2x-time-types)
title: `DecimalDigits` validation misses the ODBC 2.x time/timestamp SQL types
date: 2026-12-19
track: odbc
order: 44
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLBindParameter
- Found by: reviewer, while `3-sql-bind-parameter-apd-datetime-fields`.
- Observed: `decimal_digits_is_mapped` (`sdk/src/odbc/ffi/statement/exec.rs`)
  matches `SQL_TYPE_TIME`/`SQL_TYPE_TIMESTAMP` but not the ODBC 2.x aliases
  `SQL_TIME`/`SQL_TIMESTAMP` (10/11), so a negative `DecimalDigits` with a 2.x
  `ParameterType` is ignored instead of `HY104`.
- Expected: the SQLBindParameter reference's DecimalDigits bullet maps the
  seconds precision for the time and timestamp SQL types; the 2.x aliases are
  the same types, so a negative `DecimalDigits` should be `HY104`.
- Needed: add `SQL_TIME`/`SQL_TIMESTAMP` to `decimal_digits_is_mapped` and add
  a test; separate fix PR per D4.
- Resolved: task `decimal-digits-2x-time-types`: `decimal_digits_is_mapped`
  (`sdk/src/odbc/ffi/statement/exec.rs`) includes `SQL_TIME` (10) and
  `SQL_TIMESTAMP` (11), so a negative `DecimalDigits` with either is
  `SQL_ERROR`/`HY104` like the 3.x `SQL_TYPE_TIME`/`SQL_TYPE_TIMESTAMP`; the
  unit test `bind_parameter_validates_decimal_digits_only_for_mapped_types`,
  the harness tests `bind_parameter_argument_rules_match_the_reference` and
  `bind_parameter_ipd_reports_datetime_descriptor_fields`, and the ABI test
  `bind_parameter_decimal_digits_through_the_dll` pin it.
