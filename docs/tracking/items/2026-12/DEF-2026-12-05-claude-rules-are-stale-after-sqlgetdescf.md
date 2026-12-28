---
id: DEF-2026-12-05-claude-rules-are-stale-after-sqlgetdescf
kind: def
state: resolved
status_text: resolved (2026-12-09 closeout)
title: `.claude/rules` are stale after SQLGetDescField
date: 2026-12-05
track: odbc
order: 334
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLGetDescField
- Found by: architect, while landing `SQLGetDescField` (Phase 5)
- Observed: `.claude/rules/odbc-behavior.md` still says 39 supported ids / 55
  exported symbols and sixteen wide entrypoints, and its descriptor bullet says
  field access is not implemented. The landed branch has 44 supported ids, 65
  exported symbols, and twenty-one wide entrypoints;
  `docs/conformance-matrix.md`, `docs/handoff.md`, `DEVELOPMENT.md`, and
  `docs/roadmap.md` are updated. `.claude/rules/wire-protocol.md` is unchanged
  because this function is host-local.
- Expected: the rule files track the landed surface.
- Needed: apply the update when writes under `.claude/` are permitted; the
  harness denies architect writes. No code change. This supersedes the counts
  in the SQLNativeSqlW item above.
