---
id: SEC005-cargo-deny-missing-bans
kind: issue
state: resolved
status_text: resolved (2026-12-30, task S5, PR #1161)
title: The policy says CI runs "the same scan", but CI's `cargo deny check` omits `bans`
date: 2026-12-27
track: security
priority: low
effort: L
rationale: The policy says CI runs "the same scan", but CI's `cargo deny check` omits `bans`
evidence: `.github/workflows/ci.yml`, `docs/security-review.md`
action: run bare `cargo deny check` in CI, or narrow the prose to the explicit set; do not weaken the check.
source: docs/security/agreed-findings.md
plan: PT-21
updated: 2026-12-31
---

- Evidence: `docs/security-review.md:46-48` ("CI runs the same scan"); local
  gate `scripts/gate.ps1:83` runs bare `cargo deny check` (advisories, bans,
  licenses, sources); CI `.github/workflows/ci.yml:211` runs `cargo deny check
  advisories licenses sources`, omitting `bans`; `deny.toml` has no `[bans]`
  table.
- Problem: the policy statement is inaccurate. Practical impact is small
  because there is no `[bans]` configuration, so only the default bans lints
  differ, but the claim overstates CI coverage.
- Smallest proposed fix: run bare `cargo deny check` in CI, or narrow the
  prose to the explicit set; do not weaken the check.
- Scope: one PR touching either `ci.yml` or the policy sentence. Status:
  **open**.
- Skipped (operator): the resolution is a policy/CI-scope decision (run bare
  `cargo deny check` in CI or narrow the policy prose); either changes the
  security policy or CI scope and stays with the operator.
- **Status update (2026-12-26): still open.** `docs/security-review.md:37,46-48`
  still says `cargo deny check` covers bans and "CI runs the same scan";
  `.github/workflows/ci.yml:211` still runs `cargo deny check advisories
  licenses sources`; `deny.toml` has no `[bans]`; local gate
  `scripts/gate.ps1:83` runs bare `cargo deny check`.
- **Decision (2026-12-27, owner).** Run bare `cargo deny check` in CI
  (`.github/workflows/ci.yml:211`), matching the policy and the local gate
  (`scripts/gate.ps1:83`); `deny.toml` has no `[bans]` table today, so the
  change is one line and picks up a future `[bans]` table automatically. Do
  not narrow the prose.
- **Status (2026-12-27).** Decided — CI change pending.
- PR: #1161
- Resolved (2026-12-30, task S5): `.github/workflows/ci.yml:220` runs bare
  `cargo deny check` in the `dependency_scan` job, matching the policy
  (`docs/security-review.md:37,46-48`) and the local gate
  (`scripts/gate.ps1:1117`); the prose is unchanged and a future `[bans]`
  table is picked up automatically.
