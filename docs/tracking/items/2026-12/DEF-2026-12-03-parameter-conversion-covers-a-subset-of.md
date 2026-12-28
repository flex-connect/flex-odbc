---
id: DEF-2026-12-03-parameter-conversion-covers-a-subset-of
kind: def
state: resolved
status_text: resolved
title: Parameter conversion covers a subset of the reference matrix
date: 2026-12-03
track: odbc
order: 343
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLBindParameter
- Found by: architect, while implementing ADR 0004
- Observed: the host converts character (including character-to-decimal and
  character-to-timestamp, landed 2026-12-10), fixed integer (including the full
  unsigned 64-bit range), approximate, bit, and timestamp C values to character,
  integer, approximate, bit, decimal, and timestamp SQL targets, with the
  reference's truncation states. Date/time SQL targets, approximate-to-decimal,
  and binary values are `HYC00`.
- Expected: the [SQLBindParameter
  reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlbindparameter-function?view=sql-server-ver17)
  defines the full C-to-SQL conversion table, including the date/time targets.
- Needed: pin the remaining date/time-target, approximate-to-decimal, and binary
  conversions (a SQL Server capture is preferable).
- Resolution (2026-12-15): the input-conversion matrix in
  `sdk/src/odbc/convert/parameter.rs` implements the character, exact-numeric,
  approximate, bit, binary, date, time, and timestamp C sources across the
  character, exact-numeric, approximate, bit, binary, date, time, and timestamp
  SQL targets, including the ODBC 2.x C identifiers 9/10/11 and the reference's
  `07006`/`HYC00` family-check precedence before the value and length states.
  `SQL_C_NUMERIC`, `SQL_C_GUID`, the interval C and SQL types,
  character-to-binary, and any other defined-but-unimplemented pair stay
  `HYC00`; a pair the reference's tables do not define is `07006`. Pinned by the
  frozen `test-harness/tests/statement_parameter_conversions.rs` scenarios and
  the module's host unit tests.
