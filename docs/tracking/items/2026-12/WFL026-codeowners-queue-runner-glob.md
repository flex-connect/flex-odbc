---
id: WFL026-codeowners-queue-runner-glob
kind: issue
state: resolved
status_text: resolved (2026-12-30, task WFL057-no-server-side-rulebook-protection, PR #1129)
title: CODEOWNERS `scripts/queue-*.ps1` does not cover `scripts/queue-runner/*.ps1`
date: 2026-12-27
track: workflow
priority: low
effort: M
rationale: CODEOWNERS `scripts/queue-*.ps1` does not cover `scripts/queue-runner/*.ps1`
evidence: `.github/CODEOWNERS`
action: add `scripts/queue-runner/ @xsgao-github` to `.github/CODEOWNERS`.
source: docs/workflow/agreed-findings.md
plan: PT-20
updated: 2026-12-31
---

- Evidence: `.github/CODEOWNERS:7` lists `scripts/queue-*.ps1 @xsgao-github`;
  the runner logic lives in `scripts/queue-runner/` (`briefs.ps1`,
  `claude-invoke.ps1`, `delivery.ps1`, `lane-loop.ps1`, `progress.ps1`,
  `queue-store.ps1`, `selftest.ps1`, `task-state.ps1`, `triage.ps1`), which
  the glob does not match.
- Problem: most runner logic is outside the CODEOWNERS-protected surface.
- Smallest fix: add `scripts/queue-runner/ @xsgao-github` to
  `.github/CODEOWNERS`.
- Scope: one docs-only PR.
- Status: open (from the Grok review reconciliation, Grok 2026-12-24 m1;
  re-verified at HEAD `6561b2ee`).
- Task: WFL057-no-server-side-rulebook-protection
- PR: #1129
- Resolved (2026-12-30, task WFL057-no-server-side-rulebook-protection): `.github/CODEOWNERS` now lists
  `scripts/queue-runner/ @xsgao-github`, covering every runner script, and
  `scripts/queue-runner/delivery.ps1` refuses to auto-merge a PR that touches
  a CODEOWNERS path (operator block, left for a human merge). The external
  branch-protection requirement (Require review from Code Owners on `main`)
  is recorded as operator-applied.
