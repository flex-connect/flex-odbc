---
id: CI003-perf-benchmarks-in-unit-job
kind: issue
state: wontfix
status_text: resolved (2026-12-31, won't-do, PR #1187)
title: Perf benchmark tests (204-236 s) run inside the critical Unit tests job
date: 2026-12-31
track: ci
priority: high
effort: S
rationale: Perf benchmark tests (204-236 s) run inside the critical Unit tests job
evidence: `.github/workflows/ci.yml:734-735` (`cargo test -p flex-odbc-perf -- --test-threads=1`); step duration 204-236 s across four sampled runs; the rest of Unit tests is ~350 s
action: Run `cargo test -p flex-odbc-perf` in its own job (needs `changes`, not `build_debug`)
source: docs/ci/agreed-findings.md
updated: 2026-12-31
---

- Function: ci
- Found by: CI audit 2026-12-31 (`docs/ci/agreed-findings.md`).
- Observed: The largest step in the critical job serializes behind the host tests.
- Expected: Perf benchmark tests run in a parallel job and Unit tests drops to ~350 s.
- Needed: Run `cargo test -p flex-odbc-perf` in its own job (needs `changes`, not `build_debug`).
- Task: CI1
- PR: #1187
- Resolved (2026-12-31, won't-do): the existing `perf` job (`Performance benchmark`) is the measurement job; a separate `perf_tests` job with `needs: changes` would miss the debug target cache saved by `build_debug`. `Perf benchmark tests` stays in `unit_test`.
