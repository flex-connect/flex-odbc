---
id: DEF-2026-12-05-claude-rules-are-stale-after-sqlgetcurso
kind: def
state: resolved
status_text: resolved (2026-12-09 closeout)
title: `.claude/rules` are stale after SQLGetCursorNameW
date: 2026-12-05
track: odbc
order: 320
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLGetCursorName
- Found by: architect, while landing `SQLGetCursorNameW` (Phase 5)
- Observed: `.claude/rules/odbc-behavior.md` still says 39 supported ids / 55
  exported symbols and sixteen wide entrypoints, and its `SQLGetFunctions`
  bullet does not list `SQLGetCursorName`/`SQLGetCursorNameW` as supported. The
  landed branch has 42 supported ids, 62 exported symbols, and twenty wide
  entrypoints; `docs/conformance-matrix.md`, `docs/handoff.md`,
  `DEVELOPMENT.md`, and `docs/roadmap.md` are updated (the git-ignored
  `docs/architecture/code-map.md` snapshot was refreshed locally).
- Expected: the rule files track the landed surface (see the SQLForeignKeys
  item under "Statement and connection attributes").
- Needed: apply the update when writes under `.claude/` are permitted; the
  harness denies architect writes. No code change. This supersedes the counts
  in the SQLGetCursorName item below.
