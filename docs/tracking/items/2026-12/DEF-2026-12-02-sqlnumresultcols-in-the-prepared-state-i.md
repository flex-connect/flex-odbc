---
id: DEF-2026-12-02-sqlnumresultcols-in-the-prepared-state-i
kind: def
state: resolved
status_text: resolved
title: SQLNumResultCols in the prepared state is deferred
date: 2026-12-02
track: odbc
order: 380
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLNumResultCols
- Found by: coder, while implementing `SQLNumResultCols` (Phase 1)
- Observed: the host reports the IRD count only after a successful
  `SQLExecDirect`; `SQLPrepare`/`SQLExecute` do not exist yet, so a
  prepared-but-not-executed statement cannot report a count. The capture
  catalog has no prepared-state scenario.
- Expected: the
  [SQLNumResultCols reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlnumresultcols-function?view=sql-server-ver17)
  allows the prepared, executed, or positioned state (the prepared-state
  scenario belongs to the `SQLPrepare`/`SQLExecute` PR per ADR 0003 sequencing
  step 3).
- Resolved: `num_result_cols_after_prepare` and
  `num_result_cols_after_prepare_non_query` (Phase 0 `SQLPrepare` fixture)
  capture a prepared SELECT (count 2) and a prepared non-query (count 0). The
  host installs the IRD from the prepare reply;
  `docs/test-specs/phase-0/sql-prepare.md` pins both.
