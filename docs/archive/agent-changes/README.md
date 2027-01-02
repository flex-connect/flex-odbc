# Agent changes archive (archived 2026-12-31)

This folder was `docs/agent-changes/`: the staging area for agent-rulebook and
workflow change proposals and records (rule edits, agent-definition edits,
hook and queue-workflow changes). It is archived; new drafts no longer go here.
Rule and agent changes are applied directly to `.claude/` by an interactive
session, and workflow proposals are tracked in `docs/tracking/items/`.

Status of the 81 archived files:

- 39 closed records (applied or investigation records).
- 10 non-open records (no `Status:` line or a non-open status), including
  `six-ledger-benchmark.md` and `model-preset-rollout.md`.
- 5 applied-but-marked-open drafts, now marked `applied`:
  `browse-connect-wire-rule.md`, `column-detail-metadata-wire-rule.md`,
  `host-local-07002-rule.md`, `sql-attr-max-length-behavior-rule.md`,
  `sqlsetpos-positioning-rule.md`.
- 2 superseded drafts, now marked `superseded`:
  `task-reviewer-deferred-path.md`, `task-architect-fixture-revision-trailer.md`.
- 24 pending drafts extracted into `.claude/rules/`, `.claude/agents/`, and
  `.claude/skills/`:
  `architecture-evaluator-setup-path.md`, `bulk-operations-wire-rule.md`,
  `describe-param-timeout-wire-rule.md`,
  `driver-connect-negative-buffer-length-rule.md`,
  `end-tran-forwarding-behavior-rule.md`, `end-tran-forwarding-wire-rule.md`,
  `get-info-advertisement-rule.md`, `odbc-test-author-timeout-rule.md`,
  `phase-10-part-6-diagnostics-rules.md`,
  `sql-get-diag-field-record-fields-rule.md`,
  `sql-num-result-cols-null-output-rule.md`,
  `sqlbindparameter-streamed-output-rule.md`,
  `sqlgetfunctions-browse-connect-rule.md`, `sqlgetinfo-host-defaults-rule.md`,
  `static-cursor-self-update-detection-rules.md`,
  `structured-auth-wire-rule.md`, `task-architect-repair-brief.md`,
  `task-architect-replay-path.md`, `txn-capable-forwarding-rule.md`,
  `type-info-request-rule.md`, `wire-capabilities-rule-drift.md`,
  `wire-protocol-date-time-kinds.md`, `wire-protocol-domain-files.md`,
  `wire-results-rule-drift.md`.
- 1 proposal tracked as
  `docs/tracking/items/2027-01/WFL044-second-family-reviewer.md`:
  `second-family-reviewer.md` (resolved 2027-01-01, applied for FFI diffs,
  PR #1224).

The 24 extracted drafts keep their original `Status:` line; the list above is
the record that their content now lives in `.claude/`. Internal references
inside the archived drafts are historical and were not rewritten.
