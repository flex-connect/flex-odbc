---
id: DP021-statement-lifecycle-state-machine
kind: grooming
state: resolved
status_text: resolved (2026-12-30; fixed by 11-stmt-state #802 and 11-stmt-state-conformance #806)
title: the statement lifecycle is flag soup, not a state machine
date: 2026-12-27
track: design-patterns
priority: high
effort: L
rationale: the statement lifecycle is flag soup, not a state machine
evidence: Defect: nine fields (`executed`, `row_count`, `zero_row_searched_dml`, `prepared`, `prepared_query`, `direct_executed_query`, `prepared_columns`, `result`, `data_at_execution`) behind separate locks and atomics; transitions `reset_execution`, `mark_executed`, `mark_more_results_count`, `mark_prepared`, `clear_prepared`, `close_cursor`, `begin_exec_direct`, `begin_catalog_call`; invalid states are representable and another thread (`SQLCancel`, `SQLGetDiagField` `SQL_DIAG_CURSOR_ROW_COUNT`) can see a half-done state.
action: accepted (high), design debt, not tasked in this intake.
source: docs/architecture/agreed-findings.md
plan: PT-22
updated: 2026-12-30
---

- Defect: nine fields (`executed`, `row_count`, `zero_row_searched_dml`,
  `prepared`, `prepared_query`, `direct_executed_query`, `prepared_columns`,
  `result`, `data_at_execution`) behind separate locks and atomics; transitions
  `reset_execution`, `mark_executed`, `mark_more_results_count`,
  `mark_prepared`, `clear_prepared`, `close_cursor`, `begin_exec_direct`,
  `begin_catalog_call`; invalid states are representable and another thread
  (`SQLCancel`, `SQLGetDiagField` `SQL_DIAG_CURSOR_ROW_COUNT`) can see a
  half-done state.
- Correction: ARC045 already recorded "The full `StmtState` refactor stays design
  debt and is not tasked" (`docs/architecture/agreed-findings.md:412-413`).
  The review's own checklist ranks it #24 (high risk, after P2/P1/M4/A5).
- Disposition: accepted (high), design debt, not tasked in this intake.
- Status at 2026-12-26: **still open (design debt)**. `handles/statement.rs`
  still carries the flag/state fields (`:646` `dae`, `:811` `state`, `:858`
  `streamed`, `:861` `bulk_position_undefined`, `:866` `async_op`); S1 OOB
  discussion. Not refiled.
- Resolution (2026-12-30): fixed before this intake was filed. PR #802
  (`5b559693`, 2026-12-19) replaced the nine flag fields with one
  `Mutex<StmtState>` sum type (`sdk/src/odbc/handles/statement.rs:632`,
  `Statement.state` at `:883`); PR #806 (`7adb20a5`, 2026-12-19) fixed the
  Appendix B divergences. The 2026-12-26 re-verification misread the
  post-refactor `StmtState` fields (`dae`, `state`, `streamed`,
  `bulk_position_undefined`, `async_op`) as the old flag soup. Queue tasks
  `11-stmt-state` and `11-stmt-state-conformance` are `done`/`merged`.
