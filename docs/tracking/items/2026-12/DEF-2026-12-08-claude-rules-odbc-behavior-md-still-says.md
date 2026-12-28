---
id: DEF-2026-12-08-claude-rules-odbc-behavior-md-still-says
kind: def
state: resolved
status_text: resolved (2026-12-09 closeout)
title: `.claude/rules/odbc-behavior.md` still says explicit descriptors are HYC00
date: 2026-12-08
track: odbc
order: 216
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLSetStmtAttr, SQLGetStmtAttr, SQLSetConnectAttr, SQLGetConnectAttr

- Found by: task-tester, while capturing the explicit application-descriptor
  assignment (Phase 5)
- Observed: `.claude/rules/odbc-behavior.md`'s `SQLSetStmtAttr` bullet says the
  explicit-descriptor attributes are `HYC00` and that
  `SQL_ATTR_ROW_BIND_TYPE` above `SQL_BIND_BY_COLUMN` is rejected. The host now
  associates an explicitly allocated descriptor as
  `SQL_ATTR_APP_ROW_DESC`/`SQL_ATTR_APP_PARAM_DESC` (HY017 for another implicit
  handle, HY024 off the connection) and row-wise binding has landed; only the
  implementation-descriptor attributes stay HY017 on set.
- Expected: the rule file tracks the landed surface.
- Needed: apply the update when writes under `.claude/` are permitted; the
  harness's sensitive-file guard denies architect writes. No code change.
