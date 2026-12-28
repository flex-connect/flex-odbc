---
id: DEF-2026-12-19-sql-unbind-clears-the-bookmark-record
kind: def
state: resolved
status_text: resolved (2026-12-19, sql-unbind-bookmark-record)
title: `SQLFreeStmt(SQL_UNBIND)` clears the bookmark record
date: 2026-12-19
track: odbc
order: 45
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLFreeStmt
- Found by: reviewer, while `2-sql-bind-col-indicator-only`.
- Observed: `clear_bindings` (`sdk/src/odbc/descriptor/mod.rs:957`) resets the
  ARD bookmark record to default on `SQLFreeStmt(SQL_UNBIND)`, so a bound
  bookmark column is released.
- Expected: the SQLFreeStmt reference says `SQL_UNBIND` "does not unbind the
  bookmark column"; the bookmark record and its binding should survive.
- Needed: keep the bookmark record on `SQL_UNBIND`, correct the phase-0 and
  phase-2 spec lines that say it unbinds all columns, and add a test; separate
  fix PR per D4.
- Resolved: task `sql-unbind-bookmark-record`: `clear_bindings`
  (`sdk/src/odbc/descriptor/mod.rs`) clears only the ordinary 1-based records
  and keeps the ARD bookmark record and its binding; the unit test
  `clear_bindings_keeps_the_bookmark_record_and_its_binding` and the ABI test
  `free_stmt_unbind_keeps_the_bookmark_binding_through_the_dll` pin the
  ordinary bindings cleared, `SQL_DESC_COUNT` 0, the bookmark record and
  pointers intact, and the next fetch still writing the bound bookmark.
