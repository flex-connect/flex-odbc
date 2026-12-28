---
id: DEF-2026-12-06-claude-rules-are-stale-after-sqlproced-3
kind: def
state: resolved
status_text: resolved (2026-12-09 closeout)
title: `.claude/rules` are stale after SQLProcedureColumns
date: 2026-12-06
track: odbc
order: 311
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLProcedureColumns
- Found by: coder, while implementing `SQLProcedureColumns` (Phase 5)
- Observed: `.claude/rules/odbc-behavior.md` still shows 39 supported ids / 55
  exported symbols and has no `SQLProcedureColumns` bullet;
  `.claude/rules/wire-protocol.md` omits `get_procedure_columns = 32` and
  `GetProcedureColumnsRequest` from its envelope and optional-filter lists. The
  landed branch has 74 exported symbols, 51 supported ids, and twenty-five wide
  entrypoints; `docs/conformance-matrix.md`, `docs/handoff.md`,
  `DEVELOPMENT.md`, and `docs/roadmap.md` are updated. This supersedes the
  older counts and remains open with the other rules-staleness items.
- Expected: the rule files track the landed surface.
- Needed: apply the updates when writes under `.claude/` are permitted. The
  harness's sensitive-file guard denies architect writes to `.claude/`. No code
  change.
