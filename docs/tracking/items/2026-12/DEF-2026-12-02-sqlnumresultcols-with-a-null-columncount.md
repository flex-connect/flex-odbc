---
id: DEF-2026-12-02-sqlnumresultcols-with-a-null-columncount
kind: def
state: resolved
status_text: resolved (2026-12-24, task sql-num-result-cols-null-output-policy, PR #971)
title: SQLNumResultCols with a null ColumnCountPtr is undefined
date: 2026-12-02
track: odbc
order: 381
source: docs/deferred/archive/2026-12.md
updated: 2026-12-31
---

- Function: SQLNumResultCols
- Found by: coder, while implementing `SQLNumResultCols` (Phase 1)
- Observed: `num_result_cols_null_output` records `SQL_SUCCESS` with no write
  through the Windows Driver Manager; the reference defines no behavior for a
  null output pointer. The scenario is `dm` and never replayed.
- Expected: an application error, not driver behavior; the host leaves a null
  `ColumnCountPtr` untouched rather than inventing an error path.
- Needed: no behavior change. If a direct-FFI policy is ever wanted, capture it
  below the Driver Manager and pin it in a new scenario.
- Task: sql-num-result-cols-null-output-policy
- PR: #971
- Resolved: the reference is silent on a null `ColumnCountPtr` and lists no
  `HY009`, and both the Driver Manager and the SQL Server driver DLLs return
  `SQL_SUCCESS`, so no ODBC capture can record the policy. The direct-FFI host
  policy is `SQL_ERROR`/`HY009` (the general ODBC null-output rule), checked
  after the statement-state check (a never-executed statement with a null
  pointer is `HY010`). The existing `num_result_cols_null_output` (`flex`/`dm`)
  capture stays unchanged as a documented deviation. The policy is pinned by
  the host-policy scenario `num_result_cols_null_output_direct` (`flex`/
  `portable`, `origin: "host"`) and by the host-local test in
  `test-harness/tests/statement_num_result_cols.rs`.
