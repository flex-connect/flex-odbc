---
id: DEF-2026-12-11-sqlbindparameter-validates-decimaldigits
kind: def
state: resolved
status_text: resolved (2026-12-12, task `3-sql-bind-parameter-validation-scope`)
title: SQLBindParameter validates DecimalDigits/ColumnSize where the reference ignores them
date: 2026-12-11
track: odbc
order: 134
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLBindParameter
- Found by: tester, reconciling the SQL Server capture
- Observed: a negative `DecimalDigits` is `SQL_ERROR`/`HY104` for every SQL
  type, and a `ColumnSize` that does not fit the descriptor's `SQLLEN` is
  `SQL_ERROR`/`HY104` for every SQL type.
- Expected: the [SQLBindParameter
  reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlbindparameter-function?view=sql-server-ver17)
  maps `DecimalDigits` only for `SQL_TYPE_TIME`, `SQL_TYPE_TIMESTAMP`, and the
  interval-second types, and to the scale only for `SQL_NUMERIC`/`SQL_DECIMAL`;
  "for all other data types, the *DecimalDigits* argument is ignored". It maps
  `ColumnSize` only for the character/binary/datetime/interval length and the
  exact/approximate numeric precision; "for other data types, the *ColumnSize*
  argument is ignored".
- Capture (2026-12-11, SQLSRV32): `SQL_INTEGER` with `DecimalDigits = -1`
  (`bind_parameter_negative_decimal_digits_ignored`) and with `ColumnSize =
  SQLULEN` max (`bind_parameter_column_size_ignored_for_integer`) both bind
  successfully. A mapped type agrees with the host: `SQL_DECIMAL` with
  `DecimalDigits = -1` and `SQL_VARCHAR` with the same oversized `ColumnSize`
  are `HY104` (`bind_parameter_negative_decimal_digits_numeric`,
  `bind_parameter_column_size_out_of_range_character`).
- Needed: validate each argument only for the SQL types that map it. The two
  ignored-type scenarios are `PENDING_REPLAY` (`docs/test-specs/phase-3/sql-bind-parameter.md`).
- Resolved (2026-12-12, `fix/sqlbindparameter-validation-scope`): the host
  validates `ColumnSize` and `DecimalDigits` only for the SQL types the
  reference maps and ignores both for every other type; an unrepresentable
  ignored `ColumnSize` records a representable APD placeholder in the binding
  (the value is unused). The two ignored-type scenarios are golden and the
  mapped `HY104` cases are unchanged. The rule-file half is
  `docs/agent-changes/sqlbindparameter-validation-rule.md`; the main session
  applies it and corrects the `.claude/rules/odbc-behavior.md` `SQLBindParameter`
  bullet, which still states both checks for every type.
