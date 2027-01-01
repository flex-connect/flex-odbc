---
id: WFL017-event-log-fields-missing
kind: issue
state: resolved
status_text: resolved (2026-12-30, task W16, PR #1132)
title: `Get-EventLogFields` missing mappings for four events
date: 2026-12-27
track: workflow
priority: low
effort: M
rationale: `Get-EventLogFields` missing mappings for four events
evidence: `scripts/queue-runner/task-state.ps1`
action: add mappings (e.g., `pr-conflict-unverified` → runner/pr, `triage-invalid` → triage/triage, `repair-no-fix` → runner/blocked, `sub-item-excluded` → operator/ready).
source: docs/workflow/agreed-findings.md
plan: PT-20
updated: 2026-12-31
---

- Evidence: `docs/queue-progress.md:54-58` ("The status is an action or state
  ... not a duplicate of the message"); events at `:126,136,139`;
  `scripts/queue-control.ps1:1154`; `scripts/queue-runner/task-state.ps1:63-97`
  default `Actor='runner'; Stage=$Event`; no mapping for
  `pr-conflict-unverified`, `triage-invalid`, `repair-no-fix`,
  `sub-item-excluded`.
- Problem: the log line shows `runner: pr-conflict-unverified - ...` instead of
  a status like `pr`; `sub-item-excluded` is written by queue-control but logs
  as runner.
- Smallest fix: add mappings (e.g., `pr-conflict-unverified` → runner/pr,
  `triage-invalid` → triage/triage, `repair-no-fix` → runner/blocked,
  `sub-item-excluded` → operator/ready).
- Scope: one PR in `scripts/queue-runner/task-state.ps1` plus a self-test.
- Status: open (new, W17).
- Task: W16
- PR: #1132
- Resolved (2026-12-30, task W16): `Get-EventLogFields` maps
  `pr-conflict-unverified` → runner/pr, `triage-invalid` → triage/triage,
  `repair-no-fix` → runner/blocked, and `sub-item-excluded` → operator/ready.
  Self-test assertions in `log-format` in `scripts/queue-runner/selftest.ps1`.
