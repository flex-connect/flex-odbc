---
id: DEF-2026-12-02-closing-an-executed-prepared-statement-s
kind: def
state: resolved
status_text: resolved
title: Closing an executed prepared statement's cursor must restore the prepared IRD
date: 2026-12-02
track: odbc
order: 353
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLPrepare
- Found by: reviewer, while reviewing `SQLPrepare` (Phase 0)
- Observed: `SQLCloseCursor` and `SQLFreeStmt(SQL_CLOSE)` reset the executed
  state and clear the IRD but leave the prepared flag set. Today
  `prepared && executed` is unreachable (`SQLExecDirect` clears prepared and
  `SQLPrepare` clears executed), so no public path observes it. Once
  `SQLExecute` lands, closing the cursor of a prepared statement would leave
  `num_result_cols()` reporting `Some(0)` from an empty IRD instead of the
  prepared count or the closed-state `HY010`.
- Expected: the [SQLExecute
  reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlexecute-function?view=sql-server-ver17)
  says a prepared SELECT can be re-executed after `SQLCloseCursor`; closing the
  cursor returns the statement to the prepared state.
- Resolution: the `SQLExecute` fixture captures the sequence three ways.
  `num_result_cols_after_execute_close` reports the prepared count 2,
  `describe_col_after_execute_close` reports `name`/`SQL_WVARCHAR`/64/not
  nullable, and `col_attribute_after_execute_close` reports
  `SQL_DESC_CONCISE_TYPE` 4 and `SQL_DESC_COUNT` 2 after the close.
  `docs/test-specs/phase-0/sql-execute.md` pins them; the `SQLExecute` PR must
  restore the prepared IRD when the close returns the statement to the
  prepared state.
