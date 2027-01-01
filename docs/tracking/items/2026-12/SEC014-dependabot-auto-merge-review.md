---
id: SEC014-dependabot-auto-merge-review
kind: issue
state: wontfix
status_text: resolved (2026-12-31, accepted by owner decision, PR #1198)
title: Dependabot minor/patch updates auto-merge after required checks with no human review
date: 2026-12-27
track: security
priority: low
effort: L
rationale: Dependabot minor/patch updates auto-merge after required checks with no human review
evidence: `.github/workflows/dependabot-auto-merge.yml`
action: require human review for dependency PRs, or restrict auto-merge to a narrower class (for example patch-only or a trusted allowlist); record the decision in the policy.
source: docs/security/agreed-findings.md
plan: PT-21, PT-26
updated: 2026-12-31
---

- Evidence: `.github/workflows/dependabot-auto-merge.yml:20-33` (the
  `auto-merge` job runs `gh pr merge --auto --squash` for every Dependabot PR);
  `.github/dependabot.yml:10-11` (a green Dependabot PR enables auto-merge and
  merges once required checks pass); `.github/dependabot.yml:27-30,46-49,64-67,82-85,100-103,118-121`
  (major bumps ignored for Cargo, NuGet, and Maven; GitHub Actions majors stay
  enabled at `:7-8,123-137`).
- Problem: minor and patch dependency updates from Dependabot are auto-merged
  after required checks with no human review. Actions are pinned by SHA and
  `cargo deny` runs, which lowers the risk, but a compromised or malicious
  minor/patch release can land without review.
- Smallest proposed fix: require human review for dependency PRs, or restrict
  auto-merge to a narrower class (for example patch-only or a trusted
  allowlist); record the decision in the policy.
- Scope: one CI/policy PR. Status: **accepted by owner decision (2026-12-31,
  task S14)** — no workflow change.
- Policy: judgment call (supply-chain lens; review policy).
- From the Grok review reconciliation (Grok 2026-12-24 m9); re-verified at HEAD
  `ea76897d`.
- PR: #1198
- Resolved (2026-12-31, accepted by owner decision): keep the current
  Dependabot minor/patch auto-merge policy (owner decision 2026-12-10, PR #392);
  no workflow change. The decision and rationale are recorded in
  `docs/security-review.md` under "Dependency update policy".
