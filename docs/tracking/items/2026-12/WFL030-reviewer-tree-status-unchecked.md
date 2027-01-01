---
id: WFL030-reviewer-tree-status-unchecked
kind: issue
state: resolved
status_text: resolved (2026-12-30, already fixed)
title: `Test-ReviewerTreeUnchanged` returns OK without checking working-tree status after a recorded fix
date: 2026-12-27
track: workflow
priority: low
effort: L
rationale: `Test-ReviewerTreeUnchanged` returns OK without checking working-tree status after a recorded fix
evidence: `scripts/queue-runner/delivery.ps1`
action: run the working-tree status check before the early `Ok = $true` returns (or record the post-fix status and compare it).
source: docs/workflow/agreed-findings.md
plan: PT-21
updated: 2026-12-30
---

- Evidence: `scripts/queue-runner/delivery.ps1:2047-2061` returns `Ok = $true`
  for a `triage-fix` commit that is the branch tip and descends from the
  recorded tip; `:2063-2084` does the same for `review-fix-done`/`operator-fixed`.
  The working-tree status check is at `:2091-2100` and is skipped by those
  returns.
- Problem: a dirty working tree after a recorded triage or review fix is
  accepted by the guard.
- Smallest fix: run the working-tree status check before the early `Ok = $true`
  returns (or record the post-fix status and compare it).
- Scope: one PR in `scripts/queue-runner/delivery.ps1` plus a self-test.
- Status: open (from the Grok review reconciliation, Grok 2026-12-24 m7;
  re-verified at HEAD `6561b2ee`).
- Resolved (2026-12-30, already fixed): `Test-ReviewerTreeUnchanged` now calls
  `Test-ReviewerWorkingTreeUnchanged` before every early `Ok = $true` return
  (`scripts/queue-runner/delivery.ps1:2550-2552,2565-2567,2576-2578,2583-2585,2592-2594`),
  and the self-test covers the recorded-fix path. No further change needed.
