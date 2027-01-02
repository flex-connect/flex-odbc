---
id: CI026-ci-speedup-step1
kind: issue
state: resolved
status_text: resolved (2027-01-02, PR #1237)
title: CI speedup step 1: reuse the release perf artifact and merge debug Rust builds
date: 2027-01-01
track: ci
priority: medium
effort: M
rationale: the perf job rebuilt the release benchmark tool in its own job, build_debug ran three separate cargo builds, build_release built the Rust sample it does not ship, and docs/gate helpers made redundant git and sleep calls.
evidence: `.github/workflows/ci.yml` (`build_debug`, `build_release`, `perf`), `scripts/build-sdk.ps1`, `scripts/perf.ps1`, `scripts/test.ps1`, `scripts/check-agent-docs.ps1`, `scripts/queue-runner/claude-invoke.ps1`, `scripts/gate.ps1` (`ci-perf-uses-release-artifact`, `ci-build-release-skip-sample`, `ci-build-debug-single-rust-build`).
action: build flex-odbc-perf once in `build_release` and download it in `perf` via `CARGO_BIN_EXE_flex-odbc-perf`, skip the sample build with `build-sdk.ps1 -SkipSample`, merge debug cargo builds in CI and `test.ps1`, batch `git check-ignore` lookups, and wait on child exit instead of fixed sleeps.
source: operator note (2027-01-01)
updated: 2027-01-02
---

- Function: ci
- Found by: operator, reviewing CI and local gate runtimes
- Observed: `perf` rebuilt `flex-odbc-perf` in release with its own cargo cache; `build_debug` ran separate cargo builds for the harness, perf tool, and Rust sample; `build_release` ran `build-sdk.ps1` without skipping the debug Rust sample; `test.ps1` built the harness and Rust sample in separate invocations; `check-agent-docs.ps1` ran one `git check-ignore` per missing backticked path; `claude-invoke.ps1` slept in fixed 10 s polls.
- Expected: the release benchmark binary is built once and reused as an artifact; one debug cargo invocation builds the harness, perf tool, and Rust sample without changing coverage; the sample build can be skipped in release; docs and queue helpers avoid redundant git processes and fixed sleeps.
- Needed: add the `flex-odbc-perf-release` artifact and `CARGO_BIN_EXE_flex-odbc-perf` consumption with a missing-path fail-fast in `perf.ps1`; add `build-sdk.ps1 -SkipSample`; merge debug builds in CI and `test.ps1`; batch missing-path ignore checks in `check-agent-docs.ps1`; wait with `WaitForExit(10000)` in `claude-invoke.ps1`; update gate self-tests and docs.
- Resolved (2027-01-02): `build_release` builds `flex-odbc-perf --release --locked`, stages it into `artifacts-perf`, uploads `flex-odbc-perf-release`, keeps `save-target: 'true'`, and calls `build-sdk.ps1 -SkipSample`; `perf` needs `[build_debug, build_release]`, downloads the debug binaries and release perf tool, and sets `CARGO_BIN_EXE_flex-odbc-perf`; `perf.ps1` exits 1 naming a missing prebuilt path; `test.ps1` merges harness+rust-sample builds and `-SkipBuild` requires `rust-sidecar.exe`; `check-agent-docs.ps1` batches missing candidates through `git check-ignore --stdin -z`; `claude-invoke.ps1` wakes on child exit; gate self-tests added (`ci-perf-uses-release-artifact`, `ci-build-release-skip-sample`, `ci-build-debug-single-rust-build`).
- PR: #1237
