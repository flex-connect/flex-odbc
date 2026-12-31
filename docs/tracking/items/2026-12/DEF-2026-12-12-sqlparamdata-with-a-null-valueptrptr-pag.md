---
id: DEF-2026-12-12-sqlparamdata-with-a-null-valueptrptr-pag
kind: def
state: resolved
status_text: resolved (2026-12-24, task sql-documented-deviation-closeout, PR #983)
title: SQLParamData with a null ValuePtrPtr: page omits HY009
date: 2026-12-12
track: odbc
order: 124
rationale: resolved by task sql-documented-deviation-closeout; reference gap, the general output-pointer rule makes a null ValuePtrPtr HY009 during data at execution with no request and phase recovery; tested by param_data_null_value_ptr_is_hy009_during_data_at_execution
evidence: `docs/deferred/archive/2026-12.md:2841-2868`, `test-harness/tests/statement_parameter_execution.rs:435`
source: docs/deferred/archive/2026-12.md
updated: 2026-12-31
---

- Function: SQLParamData, SQLPutData
- Found by: tester, while writing the Phase 3 data-at-execution spec
- Observed: `SQLParamData(stmt, NULL)` returns `SQL_NEED_DATA` through the
  legacy SQLSRV32 Driver Manager (`param_data_null_value_ptr`); it does not
  report an error for the null output pointer.
- Expected: the [SQLParamData
  reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlparamdata-function?view=sql-server-ver17)
  SQLSTATE table has no `HY009` row and does not name a null `ValuePtrPtr`;
  the general ODBC rule treats an output pointer that the driver must
  dereference as `HY009` when null. Because the page is silent, this is a
  reference gap, not a capture contradiction.
- Needed: no host change is implied. The scenario is `flex/dm`: the Driver
  Manager owns output-pointer validation and the direct-FFI host is not
  replayed for it, so it stays out of the golden replay. Documented so a later
  host decision starts from the general rule.
- Task: sql-documented-deviation-closeout
- PR: #983
- Resolved (2026-12-24, sql-documented-deviation-closeout): reference-gap
  closeout; the SQLParamData page does not name a null `ValuePtrPtr`, so the
  general ODBC output-pointer rule decides `HY009`. The host returns
  `SQL_ERROR`/`HY009` during a parameter or streamed-output data-at-execution
  phase, leaves the phase active, and sends no request; outside both phases a
  null pointer is `SQL_ERROR`/`HY010`. Pinned by the new harness test
  `param_data_null_value_ptr_is_hy009_during_data_at_execution` in
  `test-harness/tests/statement_parameter_execution.rs` plus the existing
  streamed-output, column data-at-execution, and state tests named in the
  Phase 3 specs. The SQLSRV32 `SQL_NEED_DATA` capture stays a reference gap in
  `param_data_null_value_ptr` (flex/dm, not replayed); no scenario, capture,
  or baseline change.
