---
id: DEF-2026-12-02-sqlbindparameter-requires-strlen-or-indp
kind: def
state: resolved
status_text: resolved (2026-12-15, task `3-sql-bind-parameter-null-indicator`)
title: SQLBindParameter requires StrLen_or_IndPtr for input parameters
date: 2026-12-02
track: odbc
order: 363
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLBindParameter
- Found by: tester, while writing the Phase 3 spec
- Observed: a null indicator with a non-null value is `HY009`, because a NULL
  value could not otherwise be expressed.
- Expected: the [SQLBindParameter
  reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlbindparameter-function?view=sql-server-ver17)
  `HY009` covers a null value pointer *and* a null indicator; a non-null value
  with a null indicator is not an error there. The 2026-12-11 SQLSRV32 capture
  confirms it: a null `StrLen_or_IndPtr` with a non-null value binds
  successfully (`bind_parameter_null_indicator`), and a null value with an
  ordinary length indicator (9) also binds (`bind_parameter_null_value_ordinary_indicator`).
  Both replay scenarios are `PENDING_REPLAY`.
- Needed: accept a null indicator for a non-null fixed-length or non-null value
  when the execution path can express "not NULL"; keep the narrow rejection
  until then. The host's `HY009` for a null value with an ordinary indicator is
  host-defined: the reference defines `HY009` only for both null pointers and is
  otherwise silent.
- Resolved (2026-12-15, task `3-sql-bind-parameter-null-indicator`): a null
  `StrLen_or_IndPtr` with a non-null value binds for input, input/output, and
  output; the execute path reads character data to its NUL terminator and a
  fixed C type at its C size. `SQL_PARAM_OUTPUT` with both pointers null still
  discards the value, and a null value with an ordinary indicator stays the
  host-defined `HY009`. `bind_parameter_null_indicator` moves to the golden set;
  `bind_parameter_null_value_ordinary_indicator` stays `PENDING_REPLAY`.
