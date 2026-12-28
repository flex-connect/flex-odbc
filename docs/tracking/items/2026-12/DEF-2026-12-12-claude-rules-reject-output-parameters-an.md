---
id: DEF-2026-12-12-claude-rules-reject-output-parameters-an
kind: def
state: resolved
status_text: resolved (2026-12-20, docs/rules-sweep)
title: `.claude/rules` reject output parameters and are stale on C targets, sample backend, and export count
date: 2026-12-12
track: docs
order: 120
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: docs
- Found by: architecture-evaluator, while auditing `7-architecture-audit-round`
  (finding F15)
- Observed: `.claude/rules/odbc-behavior.md:330-335` says `SQL_PARAM_INPUT` is
  the only implemented kind and that `SQL_PARAM_OUTPUT`/`SQL_PARAM_INPUT_OUTPUT`
  are `HYC00`; `.claude/rules/wire-protocol.md:51-57` describes
  `repeated Parameter { number, sql_type, value }` with no direction field.
  After #479 the host binds both kinds, sends `Parameter.input_output_type`,
  and writes back `OperationResponse.output_parameters`, and the proto adds
  `OutputParameter`/`supports_output_parameters`.
- Expanded (2026-12-14 audit at `b86ae758`, still F15): `odbc-behavior.md:336`
  and `:619-620` still list `SQL_C_NUMERIC`/`GUID`/`BINARY`/interval as `HYC00`
  though `sdk/src/odbc/convert/to_c.rs:92-96` implements them; `:492` says
  "89 exported symbols, 30 wide" while the tree has 92
  (`sdk/abi-tests/exported-symbols.txt`, `DEVELOPMENT.md:390`); and
  `.claude/rules/wire-protocol.md:155` still calls all three samples CSV-backed
  though the Java sample defaults to H2 (`DEVELOPMENT.md:267-268,837-838`).
  #502 changed only `docs/agent-changes/rules-doc-sweep.md`; no `.claude/` edit
  landed.
- Expected: the rules match the shipped behavior and `proto/statement.proto`
  `:47-65` / `proto/driver.proto:97,111,199`.
- Needed: an interactive session outside the queue, because queue briefs cannot
  write under `.claude/`; extend the sweep to the C-target, export-count, and
  sample-backend sentences, and correct the stale
  `docs/architecture/doc-code-audit.md:99` row in the same change. The export
  guard `scripts/check-docs-export-surface.ps1:251-257` does not scan
  `.claude/rules/`, so it cannot catch the count drift.
- Proposal (task `7-rules-doc-sweep`):
  `docs/agent-changes/rules-doc-sweep.md` edits 2, 3, 16, and 17 hold the
  exact verbatim before/after for the behavior and wire bullets, including
  `Parameter.input_output_type` and `OperationResponse.output_parameters`.
  Main-session apply step: apply those edits, apply or reconcile the
  capability field numbers noted in the proposal's apply checklist, then close
  this entry.
- Resolved: the rules now describe `SQL_PARAM_INPUT`/`SQL_PARAM_INPUT_OUTPUT`/
  `SQL_PARAM_OUTPUT`, `Parameter.input_output_type`,
  `OperationResponse.output_parameters`, and `supports_output_parameters`; the
  C-target, export-count, and sample-backend sentences were refreshed; and
  `docs/architecture/doc-code-audit.md:99` was corrected.
