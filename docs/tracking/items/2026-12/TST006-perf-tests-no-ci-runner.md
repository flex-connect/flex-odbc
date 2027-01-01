---
id: TST006-perf-tests-no-ci-runner
kind: issue
state: resolved
status_text: resolved (2026-12-29, task Q6, PR #1097)
title: `tools/perf` tests have no CI runner; clippy excludes the crate
date: 2026-12-27
track: testing
priority: medium
effort: L
rationale: `tools/perf` tests have no CI runner; clippy excludes the crate
evidence: `.github/workflows/ci.yml`, `scripts/gate.ps1`
action: Add a `cargo test -p flex-odbc-perf -- --test-threads=1` step (or a dedicated job) and include perf in clippy.
source: docs/testing/agreed-findings.md
plan: PT-21, PT-30
updated: 2026-12-31
---

- **Evidence.** `.github/workflows/ci.yml:252` (clippy excludes
  `flex-odbc-perf`), `:561-578` (test jobs omit perf), `:968` (`perf` job runs
  `scripts/perf.ps1`); `scripts/gate.ps1` excludes perf.
- **Claim vs proof.** `tools/perf` unit and integration tests (74 src + 39
  tests) claim coverage of the perf tooling; no CI job runs
  `cargo test -p flex-odbc-perf`.
- **Problem.** Regressions in the perf crate's unit/integration tests are not
  caught by CI; the crate is also excluded from clippy.
- **Smallest proposed fix.** Add a `cargo test -p flex-odbc-perf --
  --test-threads=1` step (or a dedicated job) and include perf in clippy.
- **Scope.** One reviewable PR (`.github/workflows/ci.yml`,
  `scripts/gate.ps1`).
- **Status.** resolved.
- PR: #1097
- Resolved (2026-12-29, task Q6): CI's `Unit tests` job runs
  `cargo test -p flex-odbc-perf -- --test-threads=1`, and `scripts/gate.ps1`
  and the CI `Build (debug)` job's clippy pass include `flex-odbc-perf` in
  `cargo clippy --workspace --all-targets -- -D warnings`. The workspace
  member coverage guard lists `flex-odbc-perf` as tested; ADR 0016 sections 1
  and 6 and the gate/benchmark docs are updated to match.
