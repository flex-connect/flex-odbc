---
id: DEF-2026-12-05-claude-rules-are-stale-after-sqlgetcur-2
kind: def
state: resolved
status_text: resolved (2026-12-09 closeout)
title: `.claude/rules` are stale after SQLGetCursorName
date: 2026-12-05
track: odbc
order: 322
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLGetCursorName
- Found by: architect, while landing `SQLGetCursorName` (Phase 5)
- Observed: `.claude/rules/odbc-behavior.md` still says 39 supported ids / 55
  exported symbols, and its `SQLGetFunctions` bullet does not list
  `SQLGetCursorName` as supported. The landed branch has 42 supported ids and
  60 exported symbols; `docs/conformance-matrix.md`, `docs/handoff.md`,
  `DEVELOPMENT.md`, and `docs/roadmap.md` are updated.
- Expected: the rule files track the landed surface (see the SQLForeignKeys
  item under "Statement and connection attributes").
- Needed: apply the update when writes under `.claude/` are permitted; the
  harness denies architect writes to `.claude/`. No code change.
