---
id: DEF-2026-12-05-claude-rules-odbc-behavior-md-is-stale-a
kind: def
state: resolved
status_text: resolved (2026-12-09 closeout)
title: `.claude/rules/odbc-behavior.md` is stale after SQLNativeSqlW
date: 2026-12-05
track: odbc
order: 323
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLNativeSql
- Found by: architect, while landing `SQLNativeSqlW` (Phase 5)
- Observed: `.claude/rules/odbc-behavior.md` still says 39 supported ids / 55
  exported symbols and sixteen wide entrypoints, and has no `SQLNativeSql` or
  `SQLNativeSqlW` bullet. The landed branch has 43 supported ids, 64 exported
  symbols, and twenty-one wide entrypoints; `docs/conformance-matrix.md`,
  `docs/handoff.md`, `DEVELOPMENT.md`, and `docs/roadmap.md` are updated.
- Expected: the rule files track the landed surface (see the SQLForeignKeys
  item under "Statement and connection attributes").
- Needed: apply the update when writes under `.claude/` are permitted; the
  harness denies architect writes. No code change. This supersedes the counts
  in the SQLGetCursorName items above.
