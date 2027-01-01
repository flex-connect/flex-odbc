---
id: TST012-fixture-freeze-prbase-missing-ci
kind: issue
state: resolved
status_text: resolved (2026-12-30, task WFL050-fixture-freeze-main-delivery, PR #1116)
title: `check-fixture-freeze.ps1 -PrBase` is not run in CI
date: 2026-12-27
track: testing
priority: low
effort: L
rationale: `check-fixture-freeze.ps1 -PrBase` is not run in CI
evidence: `scripts/check-fixture-freeze.ps1`, `.github/workflows/ci.yml`
action: Add a CI step running `check-fixture-freeze.ps1 -PrBase` on pull_request events.
source: docs/testing/agreed-findings.md
plan: PT-21, PT-30
updated: 2026-12-31
---

- **Evidence.** `scripts/check-fixture-freeze.ps1:11,19,156` (`-PrBase` PR
  mode); `.github/workflows/ci.yml:159` (CI runs only `-SelfTest`);
  `scripts/gate.ps1` does not run it; only caller found is
  `scripts/queue-runner/delivery.ps1:1996`.
- **Claim vs proof.** The script claims to guard frozen paths on PRs; CI runs
  only its self-test.
- **Problem.** A hand-edit of a frozen baseline/spec in a non-queue PR is not
  gated by CI; only the queue runner calls it.
- **Smallest proposed fix.** Add a CI step running
  `check-fixture-freeze.ps1 -PrBase` on pull_request events.
- **Scope.** One reviewable PR (`.github/workflows/ci.yml`).
- **Status.** resolved.
- Task: WFL050-fixture-freeze-main-delivery
- PR: #1116
- Resolved (2026-12-30, task WFL050-fixture-freeze-main-delivery): `.github/workflows/ci.yml` now runs `check-fixture-freeze.ps1 -PrBase` on pull_request events, with a self-test case asserting the step.
