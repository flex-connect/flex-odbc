---
id: DEF-2026-12-05-claude-rules-odbc-behavior-md-is-stale-2
kind: def
state: resolved
status_text: resolved (2026-12-09 closeout)
title: `.claude/rules/odbc-behavior.md` is stale after SQLPrimaryKeysW
date: 2026-12-05
track: odbc
order: 336
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLSetStmtAttr, SQLGetStmtAttr, SQLSetConnectAttr, SQLGetConnectAttr
- Found by: architect, while landing `SQLPrimaryKeysW` (Phase 5)
- Observed: the rule file still says "sixteen wide entrypoints" and "55 exported
  symbols", and its `SQLPrimaryKeys` bullet ends "`SQLPrimaryKeysW` is Phase 5".
  The landed branch has seventeen wide entrypoints and 56 exports;
  `docs/conformance-matrix.md`, `docs/handoff.md`, `DEVELOPMENT.md`, and
  `docs/roadmap.md` are updated.
- Expected: `docs/test-specs/phase-5/sql-primary-keys-w.md` ("Shared-file
  updates (coder)", last bullet) assigns this update to the architect.
- Needed: apply the spec's planned text (seventeen wide entrypoints, 56 exports,
  and a landed-wide `SQLPrimaryKeysW` bullet) when writes under `.claude/` are
  permitted. The harness's sensitive-file guard denied every architect write to
  `.claude/` on this run, including `.claude/queue/tasks.json`. No code change.
