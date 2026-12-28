---
id: DEF-2026-12-12-claude-rules-odbc-behavior-md-still-desc
kind: def
state: resolved
status_text: resolved (2026-12-20, docs/rules-sweep)
title: `.claude/rules/odbc-behavior.md` still describes data-at-execution as `HYC00`
date: 2026-12-12
track: odbc
order: 126
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLParamData, SQLPutData
- Found by: coder, while implementing `SQLParamData`/`SQLPutData`
- Observed: the path-scoped behavior rule still says `SQLBindParameter`
  implements only `SQL_PARAM_INPUT`, with output/input-output and
  data-at-execution as `HYC00`, and its `SQLGetFunctions` bullet gives 61
  supported ids and 89 exported symbols.
- Expected: the rule should describe the input, input/output, and output kinds,
  the host-side data-at-execution flow, and the current surface (64 supported
  ids, 92 exported symbols).
- Needed: a follow-up documentation change; the lane harness forbids writing
  under `.claude/` (the same constraint as the D43–D44 audit entry above).
- Proposal (task `7-rules-doc-sweep`):
  `docs/agent-changes/rules-doc-sweep.md` edits 2 and 3 hold the exact
  verbatim before/after for the `SQLBindParameter` and
  `SQLParamData`/`SQLPutData` bullets, and edit 12 refreshes the counts to 64
  supported ids / 92 exported symbols. Main-session apply step: apply those
  edits, then close this entry.
- Resolved: the `SQLBindParameter` bullet now describes the input,
  input/output, and output kinds and the host-side data-at-execution flow
  (`SQLParamData`/`SQLPutData` bullet), and the `SQLGetFunctions` bullet
  carries the current surface (64 supported ids, 92 exported symbols, 30 wide).
