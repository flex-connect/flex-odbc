---
id: DEF-2026-12-05-claude-rules-are-stale-after-sqlsetcur-2
kind: def
state: resolved
status_text: resolved (2026-12-09 closeout)
title: `.claude/rules` are stale after SQLSetCursorName
date: 2026-12-05
track: odbc
order: 319
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLSetCursorName
- Found by: architect, while landing `SQLSetCursorName` (Phase 5)
- Observed: `.claude/rules/odbc-behavior.md` still says 39 supported ids / 55
  exported symbols, and its `SQLGetFunctions` bullet does not list
  `SQLSetCursorName` as supported. The landed branch has 41 supported ids and
  59 exported symbols; `docs/conformance-matrix.md`, `docs/handoff.md`, and
  `DEVELOPMENT.md` are updated.
- Expected: the rule files track the landed surface (see the SQLForeignKeys
  item under "Statement and connection attributes").
- Needed: apply the update when writes under `.claude/` are permitted. No code
  change.
