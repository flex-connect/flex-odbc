---
id: ARC028-wire-rule-date-time-kinds
kind: issue
state: resolved
status_text: resolved (2026-12-31, task V7, PR #1179)
title: The normative wire rule still omits the `date`/`time` `Value` kinds (ARC036-wire-rule-page-size-kinds residual)
date: 2026-12-27
track: architecture
priority: low
effort: M
rationale: The normative wire rule still omits the `date`/`time` `Value` kinds (ARC036-wire-rule-page-size-kinds residual)
evidence: `.claude/rules/wire-protocol.md`
action: add `date` and `time` to the list at `.claude/rules/wire-protocol.md:100-101`.
source: docs/architecture/agreed-findings.md
plan: PT-20
updated: 2026-12-31
---

- Evidence: `.claude/rules/wire-protocol.md:100-101` says a non-NULL cell
  carries a typed `Value` "(integer, decimal, double, bit, text, timestamp, or
  binary)"; `proto/row.proto:31-32` defines `DateValue date = 8` and
  `TimeValue time = 9`.
- Problem: the path-scoped wire rule is the normative contract a coder or
  tester follows; it lists seven kinds where the schema has nine. A reader
  could treat `date`/`time` as unknown or omit them from a new decoder.
- Smallest fix: add `date` and `time` to the list at
  `.claude/rules/wire-protocol.md:100-101`.
- Scope: one docs-only change to `.claude/rules/wire-protocol.md`.
- Classification: documented-rule violation. Operator-applied (a lane cannot
  write `.claude/`), same constraint as F15/ARC036-wire-rule-page-size-kinds.
- Counter-round: accepted (low).
- Status: resolved (2026-12-31, task V7). Residual of ARC036-wire-rule-page-size-kinds.
- Task: V7
- PR: #1179
- Resolved (2026-12-31, task V7):
  `docs/agent-changes/wire-protocol-date-time-kinds.md` carries the exact
  operator-applied wording for `.claude/rules/wire-protocol.md:100-101` (adds
  `date` and `time` to the `Value` kinds).
