---
id: DEF-2026-12-06-claude-rules-are-stale-after-sqlprocedur
kind: def
state: resolved
status_text: resolved (2026-12-09 closeout)
title: `.claude/rules` are stale after SQLProcedureColumnsW
date: 2026-12-06
track: odbc
order: 305
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLSetStmtAttr, SQLGetStmtAttr, SQLSetConnectAttr, SQLGetConnectAttr
- Found by: architect, while landing `SQLProcedureColumnsW` (Phase 5)
- Observed: `.claude/rules/odbc-behavior.md` still shows the pre-Phase-5
  counts (39 supported ids / 55 exported symbols, sixteen wide entrypoints) and
  has no `SQLProcedureColumns`/`SQLProcedureColumnsW` bullet; its `SQLTables`
  bullet still ends "Only `SQLForeignKeys` remains", and its `SQLPrimaryKeys`
  bullet says "`SQLPrimaryKeysW` is Phase 5".
  `.claude/rules/wire-protocol.md` omits the later catalog envelope entries
  (`get_foreign_keys = 28`, `get_statistics = 29`, `get_procedures = 31`,
  `get_procedure_columns = 32`) and their requests from its envelope and
  optional-filter lists. The landed branch has 78 exported symbols, 51 supported
  ids, and twenty-seven wide entrypoints; `docs/conformance-matrix.md`,
  `docs/handoff.md`, `DEVELOPMENT.md`, and `docs/roadmap.md` are updated. This
  supersedes the older counts in the SQLProceduresW and earlier entries; all
  remain open.
- Expected: the rule files track the landed surface; the spec's "Shared-file
  updates (coder)" section assigns the rule-file text to the architect.
- Needed: apply the updates when writes under `.claude/` are permitted. The
  harness's sensitive-file guard denies architect writes to `.claude/`. No code
  change.
