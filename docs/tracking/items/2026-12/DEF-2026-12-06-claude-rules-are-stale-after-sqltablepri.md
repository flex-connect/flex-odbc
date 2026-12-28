---
id: DEF-2026-12-06-claude-rules-are-stale-after-sqltablepri
kind: def
state: resolved
status_text: resolved (2026-12-09 closeout)
title: `.claude/rules` are stale after SQLTablePrivileges
date: 2026-12-06
track: odbc
order: 313
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLTablePrivileges
- Found by: reviewer, while reviewing `SQLTablePrivileges` (Phase 5)
- Observed: `.claude/rules/odbc-behavior.md` still shows 39 supported ids / 55
  exported symbols and has no `SQLTablePrivileges` bullet; its `SQLTables`
  bullet still says only `SQLForeignKeys` remains. `.claude/rules/wire-protocol.md`
  omits `get_table_privileges = 33` (and the earlier 29/31/32 entries) from its
  envelope list. The wide `SQLTablePrivilegesW` followed on the same branch
  (2026-12-06), so the branch now has 80 exported symbols, 52 supported ids,
  and twenty-eight wide entrypoints; `docs/conformance-matrix.md`,
  `docs/handoff.md`, `DEVELOPMENT.md`, and `docs/roadmap.md` are updated. This
  supersedes the older counts and remains open with the other rules-staleness
  items. The rules also need the `SQLTablePrivilegesW` wide-list entry beside
  the ANSI bullet recorded here.
- Expected: the rule files track the landed surface.
- Needed: apply the updates when writes under `.claude/` are permitted. The
  harness's sensitive-file guard denies architect writes to `.claude/`. No code
  change.
