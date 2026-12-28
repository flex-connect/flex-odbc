---
id: DEF-2026-12-06-claude-rules-are-stale-after-sqlcolumnpr
kind: def
state: resolved
status_text: resolved (2026-12-09 closeout)
title: `.claude/rules` are stale after SQLColumnPrivileges
date: 2026-12-06
track: odbc
order: 314
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLColumnPrivileges
- Found by: architect, while landing `SQLColumnPrivileges` (Phase 5)
- Observed: `.claude/rules/odbc-behavior.md` still shows 39 supported ids / 55
  exported symbols and has no `SQLColumnPrivileges` bullet; its `SQLTables`
  bullet still says only `SQLForeignKeys` remains. `.claude/rules/wire-protocol.md`
  omits `get_column_privileges = 34` (and the earlier catalog entries) from its
  envelope list. The ANSI slice adds one export, so the surface at that point
  was 81 exported symbols, 53 supported ids, and twenty-eight wide entrypoints;
  `docs/conformance-matrix.md`, `docs/handoff.md`, `DEVELOPMENT.md`,
  `README.md`, and `docs/roadmap.md` are updated. The wide
  `SQLColumnPrivilegesW` followed on the same branch (2026-12-06), so the
  branch now has 82 exported symbols, 53 supported ids, and twenty-nine wide
  entrypoints; `docs/conformance-matrix.md`, `docs/handoff.md`,
  `DEVELOPMENT.md`, and `docs/roadmap.md` are updated for the wide form. The
  rules also need the `SQLColumnPrivilegesW` wide-list entry beside the ANSI
  bullet recorded here. This supersedes the older counts and remains open with
  the other rules-staleness items.
- Expected: the rule files track the landed surface.
- Needed: apply the updates when writes under `.claude/` are permitted. The
  harness's sensitive-file guard denies architect writes to `.claude/`. No code
  change.
