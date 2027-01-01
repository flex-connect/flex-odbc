---
id: WIR009-sql-position-wire-contradiction
kind: issue
state: resolved
status_text: resolved (2026-12-31, task V9, PR #1185)
title: `SQL_POSITION` "never crosses the wire" contradicted by lock-changing `SetPosOperation::Position`
date: 2026-12-27
track: wire
priority: low
effort: M
rationale: `SQL_POSITION` "never crosses the wire" contradicted by lock-changing `SetPosOperation::Position`
evidence: `.claude/rules/wire-protocol.md`, `.claude/rules/wire-results.md`, `proto/statement.proto`
action: Update the rule and proto comment to say a plain `SQL_POSITION` stays host-local while a lock-changing `SQL_POSITION` crosses as `SetPosOperation::Position`.
source: docs/wire/agreed-findings.md
plan: PT-20
updated: 2026-12-31
---

- **Evidence.** `.claude/rules/wire-protocol.md:45-46`;
  `.claude/rules/wire-results.md:69-70`; `.claude/rules/odbc-cursor.md`;
  `proto/statement.proto:115-116`;
  `sdk/src/odbc/ffi/statement/fetch.rs:599-604`;
  `test-harness/src/bin/mock_sidecar/mod.rs:2960`.
- **Compatibility direction.** Docs vs code.
- **Failure mode.** The rule and proto comment say `SQL_POSITION` never crosses
  the wire; the host sends `SetPosOperation::Position` when `SQL_POSITION`
  carries a lock change (`lock_type != SQL_LOCK_NO_CHANGE`), and the mock
  handles `Position`.
- **Problem.** The documented invariant is false for a lock-changing
  `SQL_POSITION`.
- **Smallest proposed fix.** Update the rule and proto comment to say a plain
  `SQL_POSITION` stays host-local while a lock-changing `SQL_POSITION` crosses
  as `SetPosOperation::Position`.
- **Scope.** One reviewable PR (docs + proto comment).
- **Status.** resolved (2026-12-31, task V9).
- PR: #1185
- Resolved (2026-12-31, task V9):
  `docs/agent-changes/static-cursor-self-update-detection-rules.md` carries the
  exact operator-applied wording for `.claude/rules/wire-protocol.md:44-46`
  (the `set_pos` envelope entry) and `.claude/rules/wire-results.md:66-70`
  (the positioned-updates bullet): a plain `SQL_POSITION` with
  `SQL_LOCK_NO_CHANGE` stays host-local, while a lock-changing `SQL_POSITION`
  with `SQL_LOCK_EXCLUSIVE` or `SQL_LOCK_UNLOCK` crosses as
  `SET_POS_OPERATION_POSITION`. The `proto/statement.proto:115-119` comment on
  `SetPosOperation` now states the same distinction.
