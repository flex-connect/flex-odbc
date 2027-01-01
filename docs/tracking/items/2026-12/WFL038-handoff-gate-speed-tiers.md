---
id: WFL038-handoff-gate-speed-tiers
kind: issue
state: resolved
status_text: resolved (2026-12-29, task W38, PR #1110)
title: local handoff gate speed lacks path tiers concurrent docs checks and script self-tests
date: 2026-12-29
track: workflow
priority: medium
effort: L
rationale: the local handoff gate runs docs pre-checks serially before the Rust build, never reuses a green Rust result for scripts-only changes, and does not run the CI script self-tests when scripts change, so tooling changes pay the full Rust gate without catching script regressions locally.
evidence: `scripts/gate.ps1`, `scripts/queue-runner/triage.ps1`, `.github/workflows/ci.yml`, `DEVELOPMENT.md`, `docs/queue-lanes.md`
action: run the docs pre-checks concurrently with the Rust build, add a scripts-only path tier that skips Rust and runs the CI script self-tests, record per-tier gate cache results keyed by tree and commit, add a -Full override, and mirror the scripts-only tier in triage Get-TriageGatePlan.
source: operator note (2026-12-29)
updated: 2026-12-31
---

- Evidence: `scripts/gate.ps1` runs the eight docs pre-checks sequentially
  before the Rust tiers, only skips Rust for docs-only diffs, keeps one
  top-level green cache entry, and has no script self-test step.
- Problem: a scripts-only change pays the full Rust gate, a docs or scripts
  follow-up to a green tree re-runs Rust when the cache only records docs
  reuse, and script self-test regressions surface only in CI.
- Action: keep `-Throttle 4`, run the docs pre-checks concurrently with fmt,
  clippy, and `test.ps1`, classify scripts-only diffs (only `scripts/` and
  non-Rust-read `docs/`, with at least one `scripts/` path) to skip Rust and
  run the CI Script self-tests job commands and PSScriptAnalyzer when
  available, record per-tier results under `tiers.rust` in
  `.local/gate-last-green.json` with a conservative Rust-surface path list,
  add `-Full`, and mirror the scripts-only tier in triage.
- Scope: `scripts/gate.ps1`, `scripts/queue-runner/triage.ps1`,
  `scripts/queue-runner/selftest.ps1`, `CLAUDE.md`, `DEVELOPMENT.md`,
  `docs/queue-lanes.md`, `docs/tracking/items/2026-12/WFL038-handoff-gate-speed-tiers.md`,
  `docs/tracking/items.csv`.
- PR: #1110
- Resolved (2026-12-29, task W38): the gate runs the docs pre-checks as child
  processes concurrently with the Rust build (the suite runs after them), skips Rust for
  scripts-only diffs while running the CI script self-tests and
  PSScriptAnalyzer when installed, records `tiers.rust` in the gate cache and
  reuses it when only docs or scripts changed since the green tree, accepts
  `-Full` to force the full gate, and triage maps scripts-only fixes to a
  10-minute `scripts` gate plan.
