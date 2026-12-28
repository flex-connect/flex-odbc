---
id: DEF-2026-12-24-claude-rules-odbc-behavior-data-at-execution
kind: def
state: resolved
status_text: resolved (2026-12-24, interactive apply)
title: `.claude/rules/odbc-behavior.md` still says `SQLSetPos` data-at-execution is `HYC00` and omits the `SQLSetEnvAttr` phase gate
date: 2026-12-24
track: docs
order: 10
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: docs
- Task: data-at-execution-phase-gaps
- Found by: reviewer, while reviewing `data-at-execution-phase-gaps`.
- Observed: the host now implements the column data-at-execution flow for
  `SQLBulkOperations` and `SQLSetPos` (`SQL_NEED_DATA`, `SQLParamData`
  bound-address tokens row-major, `SQLPutData` chunks, final `SQLParamData`
  performing the operation) and the environment-wide `SQLSetEnvAttr` `HY010`
  gate during the streamed-output (`SQL_PARAM_DATA_AVAILABLE`) and
  `SQL_NEED_DATA` phases, but `.claude/rules/odbc-behavior.md` still says the
  `SQLSetPos` data-at-execution length is `HYC00`, does not state the column
  flow for `SQLBulkOperations`/`SQLSetPos`, and omits `SQLSetEnvAttr` from the
  `HY010` phase gate list. The lane cannot write `.claude/`.
- Expected: the rule describes the column data-at-execution flow and the
  `SQLSetEnvAttr` phase gate, matching ADR 0040 decision 8 and the phase-5 /
  phase-9 / phase-10 specs.
- Needed: an operator edit to `.claude/rules/odbc-behavior.md` following the
  updated draft `docs/agent-changes/bulk-operations-behavior-rule.md`.
- Resolved (2026-12-24, interactive apply): the `SQLSetPos` bullet now
  describes the column data-at-execution flow and the `SQLBulkOperations`
  bullet is added; the `SQLSetEnvAttr`/`SQLGetEnvAttr` bullet carries the
  environment-wide `HY010` phase gate, and `SQLSetEnvAttr` is in the
  `SQL_NEED_DATA` gate list.
