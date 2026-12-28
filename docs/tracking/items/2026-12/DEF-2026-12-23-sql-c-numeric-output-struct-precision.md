---
id: DEF-2026-12-23-sql-c-numeric-output-struct-precision
kind: def
state: resolved
status_text: resolved (2026-12-23, task sql-bind-parameter-deferred-closeout)
title: `SQL_C_NUMERIC` output write-back precision byte differs from SQLSRV32
date: 2026-12-23
track: odbc
order: 17
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLBindParameter
- Task: sql-parameter-conversion-fixes
- Found by: tester, while capturing `bind_parameter_execute_output_numeric`
- Observed: SQLSRV32 writes a `SQL_NUMERIC_STRUCT` with precision byte 38 for an
  integer source (`26 00 01 04 ...`, scenario
  `bind_parameter_execute_output_numeric`), while the host's
  `numeric::to_numeric_struct` writes the source digit count 1. The SQL C Data
  Types footnote [f] calls the output precision driver-defined.
- Expected: footnote [f] makes the precision field driver-defined; the capture
  is therefore the oracle where the reference is silent, so the host precision
  byte and the SQLSRV32 capture differ by a documented driver-defined choice.
- Needed: decide whether to align the host output precision byte with SQLSRV32
  (38) or keep the digit-count convention; until then
  `bind_parameter_execute_output_numeric` stays an explicit `PENDING_REPLAY`
  entry after the output gate lands.
- Resolved (2026-12-23, sql-bind-parameter-deferred-closeout): the precision
  byte is aligned with SQLSRV32 (38). Footnote [f] makes the output precision
  driver-defined, so the capture is the oracle; 38 is also the driver's
  declared `NUMERIC_SOURCE_PRECISION_DEFAULT`. `numeric::to_numeric_struct`
  now writes 38 for every `SQL_C_NUMERIC` output (SQLGetData, SQLBindCol,
  output write-back, streamed output); the specs and host-local tests are
  updated, and `bind_parameter_execute_output_numeric` moved out of
  `PENDING_REPLAY` to the golden set.
