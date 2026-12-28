---
id: DEF-2026-12-22-claude-rules-odbc-behavior-sqlsetpos-positioning
kind: def
state: resolved
status_text: resolved (2026-12-24, interactive apply)
title: `.claude/rules/odbc-behavior.md` `SQLSetPos` bullet still says UPDATE/DELETE positioning is open
date: 2026-12-22
track: docs
order: 27
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: docs
- Found by: coder, while `sqlsetpos-positioning`.
- Observed: the `SQLSetPos` bullet in `.claude/rules/odbc-behavior.md` says
  "Every operation positions the cursor on `RowNumber` (ADR 0010 decision 13);
  UPDATE/DELETE positioning is currently open in `docs/deferred/open.md`
  (`DEF-2026-12-20-sqlsetpos-update-delete-do-not-position-the-row`)." The host
  now positions on `RowNumber` for UPDATE and DELETE and refreshes the buffered
  row from the updated rowset element on UPDATE; the lane cannot write
  `.claude/`.
- Expected: the bullet should say every operation positions the cursor on
  `RowNumber` (ADR 0010 decision 13), and UPDATE refreshes the buffered row
  from the updated rowset element.
- Needed: an operator edit to `.claude/rules/odbc-behavior.md`; the lane cannot
  write `.claude/`. Draft: `docs/agent-changes/sqlsetpos-positioning-rule.md`.
- Resolved (2026-12-24, interactive apply): the `SQLSetPos` bullet now says
  every operation positions the cursor on `RowNumber` (ADR 0010 decision 13),
  and UPDATE refreshes the buffered row from the updated rowset element.
