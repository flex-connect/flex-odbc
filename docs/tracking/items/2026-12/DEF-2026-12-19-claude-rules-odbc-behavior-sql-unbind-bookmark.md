---
id: DEF-2026-12-19-claude-rules-odbc-behavior-sql-unbind-bookmark
kind: def
state: resolved
status_text: resolved (2026-12-20, docs/rules-sweep)
title: `.claude/rules/odbc-behavior.md` SQLBindCol bullet omits the `SQL_UNBIND` bookmark exception
date: 2026-12-19
track: docs
order: 39
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: docs
- Found by: coder, while `sql-unbind-bookmark-record`.
- Observed: the `SQLBindCol` bullet in `.claude/rules/odbc-behavior.md` says
  "`SQLFreeStmt(SQL_UNBIND)` clears them and resets `SQL_DESC_COUNT` to 0"
  without the bookmark exception; the SQLFreeStmt reference says `SQL_UNBIND`
  does not unbind the bookmark column, and `clear_bindings` now keeps the ARD
  bookmark record and its binding.
- Expected: the rule should say `SQL_UNBIND` clears the ordinary column
  bindings and resets `SQL_DESC_COUNT` to 0 while keeping the bookmark record
  and its binding.
- Needed: an operator edit to `.claude/rules/odbc-behavior.md`; the lane cannot
  write `.claude/`.
- Resolved: the `SQLBindCol` bullet now says `SQLFreeStmt(SQL_UNBIND)` clears
  the ordinary column bindings and resets `SQL_DESC_COUNT` to 0 while keeping
  the bookmark record and its binding.
