---
id: DEF-2026-12-20-claude-rules-odbc-behavior-sql-getdata-extensions
kind: def
state: resolved
status_text: resolved (2026-12-20, docs/rules-sweep)
title: `.claude/rules/odbc-behavior.md` `SQL_GETDATA_EXTENSIONS` is stale
date: 2026-12-20
track: docs
order: 38
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: docs
- Found by: reviewer, while `block-cursor-sqlgetdata`.
- Observed: the `SQLGetInfo` bullet in `.claude/rules/odbc-behavior.md` says
  `SQL_GETDATA_EXTENSIONS` is `SQL_GD_ANY_COLUMN | SQL_GD_ANY_ORDER`
  (`SQLUINTEGER` 3); ADR 0010 decision 15 now advertises `SQL_GD_BLOCK` (7).
  The `SQLGetData` bullet does not mention the scrollable block-rowset
  positioned-row rule, the forward-only block-rowset `HY109`, or the
  deleted/unfetchable positioned-row `HY109`.
- Expected: the rule should say `SQL_GD_ANY_COLUMN | SQL_GD_ANY_ORDER |
  SQL_GD_BLOCK` (`SQLUINTEGER` 7) and describe the block-rowset `SQLGetData`
  behavior (ADR 0010 decision 15).
- Needed: an operator edit to `.claude/rules/odbc-behavior.md`; the lane cannot
  write `.claude/`. Draft: `docs/agent-changes/sql-getdata-block-rowset-rule.md`.
- Resolved: the `SQLGetInfo` bullet now reports `SQL_GETDATA_EXTENSIONS` as
  `SQL_GD_ANY_COLUMN | SQL_GD_ANY_ORDER | SQL_GD_BLOCK` (`SQLUINTEGER` 7), and
  the `SQLGetData` bullet describes the block-rowset rules (forward-only rowset
  larger than one row `HY109`, scrollable positioned row, deleted or
  unfetchable positioned row `HY109`, ADR 0010 decision 15).
