---
id: WFL032-early-pr-conflict-detection
kind: issue
state: resolved
status_text: resolved (2026-12-29, task W32, PR #1075)
title: early PR submission does not detect merge conflicts until review finishes
date: 2026-12-29
track: workflow
priority: medium
effort: M
rationale: early PR submission opens the PR at stage implemented but does not check for merge conflicts until the check wait after review finishes, so a conflicting PR spends the review window before it is repaired.
evidence: `scripts/queue-runner/delivery.ps1`, `scripts/queue-runner/claude-invoke.ps1`, `docs/queue-lanes.md`
action: probe for a merge conflict immediately after the early PR is recorded; stop the architect on a verified conflict, run the bounded conflict repair cycle, restart the architect on the repaired branch when repair succeeds, and keep the check-wait conflict path as the backstop.
source: operator note (2026-12-29)
updated: 2026-12-31
---

- Evidence: `scripts/queue-runner/delivery.ps1` `Invoke-EarlyPrSubmit` records the
  early PR and returns before any conflict probe; only `Wait-ForChecks` checks
  mergeability.
- Problem: a PR that conflicts with `origin/main` is not detected until review
  finishes and delivery reaches the check wait, wasting the review window.
- Smallest proposed fix: probe the local merge-tree right after the early PR is
  recorded, stop the architect child on a verified conflict, run
  `Invoke-ConflictRepairCycle`, and restart the architect with the same brief at
  stage implemented when the repair succeeds.
- Scope: `scripts/queue-runner/delivery.ps1` (`Get-PrConflictPaths`,
  `Test-PrConflicting`, `Get-EarlyPrSubmitAction`, `Invoke-EarlyPrConflictRepair`,
  `Invoke-EarlyPrSubmit`), `scripts/queue-runner/claude-invoke.ps1`, and the
  queue-lanes and queue-progress docs.
- PR: #1075
- Resolved (2026-12-29, task W32): early PR submission now probes conflicts with
  `Get-ConflictingPaths` as soon as the PR is recorded (a probe error is logged
  and treated as a clean early PR), reports `{Submitted, PrNumber, Conflict,
  Paths}`, and `Invoke-Claude` kills the architect child on a conflict, runs
  `Invoke-EarlyPrConflictRepair` with the local merge-tree probe, and restarts
  the architect at stage implemented when the repair succeeds, no conflict is
  confirmed on re-probe, or the repair cycle reports the `conflict-unverified`
  sentinel; only a confirmed conflict whose repair fails with any other reason
  returns a failed result. The check-wait conflict path remains the backstop and
  the docs record the abort/repair/restart flow.
