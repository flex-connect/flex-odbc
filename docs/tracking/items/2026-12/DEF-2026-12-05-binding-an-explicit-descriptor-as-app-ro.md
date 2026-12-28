---
id: DEF-2026-12-05-binding-an-explicit-descriptor-as-app-ro
kind: def
state: resolved
status_text: resolved
title: Binding an explicit descriptor as APP_ROW_DESC/APP_PARAM_DESC
date: 2026-12-05
track: odbc
order: 327
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLGetDescField
- Found by: task-tester, while capturing `SQLGetDescField` (Phase 5)
- Observed: `SQLSetStmtAttr(SQL_ATTR_APP_ROW_DESC/APP_PARAM_DESC)` with an
  explicitly allocated descriptor returns `SQL_SUCCESS` from SQLSRV32
  (`set_stmt_attr_app_descriptor_assignment`), but the host rejected the
  assignment with `HYC00` because explicit-descriptor binding was not
  implemented.
- Expected: the reference allows an explicit descriptor to be assigned as an
  application descriptor; ADR 0006 scoped that to the `SQLSetStmtAttr` /
  `SQLSetDescField` work. The scenario was in `PENDING_REPLAY` with this
  reason.
- Resolved 2026-12-08 by `5-sql-set-stmt-attr-app-desc`: the host associates an
  explicit descriptor on the statement's connection, reports it from
  `SQLGetStmtAttr`, routes the ARD/APD binds and header attributes through it,
  and reverts on `SQL_NULL_DESC`, the original implicit handle, or descriptor
  free. `set_stmt_attr_app_descriptor_assignment` replays green and is out of
  `PENDING_REPLAY`.
