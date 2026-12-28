---
id: DEF-2026-12-05-claude-rules-are-stale-after-sqlsetcurso
kind: def
state: resolved
status_text: resolved (2026-12-09 closeout)
title: `.claude/rules` are stale after SQLSetCursorNameW
date: 2026-12-05
track: odbc
order: 317
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLSetCursorName
- Found by: architect, while landing `SQLSetCursorNameW` (Phase 5)
- Observed: `.claude/rules/odbc-behavior.md` still says 39 supported ids / 55
  exported symbols, omits `SQLSetCursorName`/`SQLSetCursorNameW` from its
  entrypoint and `SQLGetFunctions` bullets, and says sixteen wide entrypoints.
  The landed branch has 42 supported ids, 61 exported symbols, and nineteen
  wide entrypoints; `docs/conformance-matrix.md`, `docs/handoff.md`,
  `DEVELOPMENT.md`, and `docs/roadmap.md` are updated.
- Expected: the rule files track the landed surface (see the SQLForeignKeys
  item under "Statement and connection attributes").
- Needed: apply the update when writes under `.claude/` are permitted; the
  harness denies architect writes. No code change.
