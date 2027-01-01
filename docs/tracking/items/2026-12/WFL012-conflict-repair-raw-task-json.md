---
id: WFL012-conflict-repair-raw-task-json
kind: issue
state: resolved
status_text: resolved (2026-12-30, task W12, PR #1122)
title: conflict-repair brief carries raw task JSON, bypassing `Remove-CredentialText`
date: 2026-12-27
track: workflow
priority: medium
effort: M
rationale: conflict-repair brief carries raw task JSON, bypassing `Remove-CredentialText`
evidence: `scripts/queue-runner/briefs.ps1`
action: use `Get-TaskCompact $Task` at `briefs.ps1:383`.
source: docs/workflow/agreed-findings.md
plan: PT-20
updated: 2026-12-31
---

- Evidence: `docs/ai-assisted-development.md:675` ("`Remove-CredentialText`
  scrubs keys, tokens, passwords, JWTs, and URL userinfo from errors, progress
  details, and briefs"); `scripts/queue-runner/briefs.ps1:383`
  `$taskJson = $Task | ConvertTo-Json -Depth 10` (raw `notes`/`last_error`);
  `Get-TaskCompact` at `:96-107` scrubs and is used at `:490` but not here.
- Problem: a credential in `notes` or `last_error` reaches the conflict-repair
  brief unscrubbed.
- Smallest fix: use `Get-TaskCompact $Task` at `briefs.ps1:383`.
- Scope: one PR in `scripts/queue-runner/briefs.ps1` plus a self-test.
- Status: open (new, W12).
- PR: #1122
- Resolved (2026-12-30, task W12): `Build-ArchitectConflictRepairBrief`
  now carries `Get-TaskCompact $Task` instead of raw `ConvertTo-Json`, so
  `notes` and `last_error` are scrubbed by `Remove-CredentialText`; self-test
  `repair-brief-credentials` in `scripts/queue-runner/selftest.ps1`.
