---
id: DEF-2026-12-05-claude-rules-are-stale-after-sqlforeignk
kind: def
state: resolved
status_text: resolved (2026-12-09 closeout)
title: `.claude/rules` are stale after SQLForeignKeys and SQLForeignKeysW
date: 2026-12-05
track: odbc
order: 335
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLSetStmtAttr, SQLGetStmtAttr, SQLSetConnectAttr, SQLGetConnectAttr
- Found by: reviewer, while reviewing `SQLForeignKeys` (Phase 5); extended by
  the architect while landing `SQLForeignKeysW`
- Observed: `.claude/rules/odbc-behavior.md` still shows 39 supported ids / 55
  exported symbols and its `SQLTables` bullet ends "Only `SQLForeignKeys`
  remains", with no `SQLForeignKeys`/`SQLForeignKeysW` bullet;
  `.claude/rules/wire-protocol.md` omits `get_foreign_keys = 28` and
  `GetForeignKeysRequest` from its envelope and optional-filter lists. The
  landed branch has 40 supported ids, 58 exported symbols, and eighteen wide
  entrypoints; `docs/conformance-matrix.md`, `docs/handoff.md`,
  `DEVELOPMENT.md`, and `docs/roadmap.md` are updated.
- Expected: the rule files track the landed surface; the spec's "Shared-file
  updates (coder)" section assigns the rule-file text to the architect.
- Needed: apply the updates when writes under `.claude/` are permitted. The
  harness's sensitive-file guard denied every architect write to `.claude/` on
  this run. No code change. This supersedes the counts in the SQLPrimaryKeysW
  item below; both remain open.
