---
id: CI033-ci-speedup-followups
kind: issue
state: resolved
status_text: resolved (2027-01-02, PR #1252)
title: CI speedup follow-ups: overlap Rust tests tail steps, combine Build (debug) setup DLL build, investigate flex_odbc_server flake
date: 2027-01-02
track: ci
priority: low
effort: S
rationale: After CI032 (PR #1247), the main CI critical path is Change detection (10 s) -> Build (debug) (2m29) -> Rust tests (4m58). The Rust tests job runs three tail steps sequentially after the unit test wave (Perf DLL transport parity 3 s, Proto schema compatibility guard 18 s, TLS 307 tests 40 s = 61 s), Build (debug) runs the setup DLL build (35 s) and the harness/perf/sample/client-simulator build (28 s) as separate cargo invocations, and `flex-odbc-server/flex_odbc_server` flaked once (exit 101, 15.0 s) and passed on serial retry (11.8 s), adding ~12 s to the critical path.
evidence: `.github/workflows/ci.yml` (`unit_test`, `build_debug`), main CI run 53309881736 (2027-01-02, commit e465fc79), `scripts/run-test-binaries.ps1`.
action: run the Rust tests tail steps concurrently with the unit test wave or with each other; combine the Build (debug) setup DLL build with the harness/perf/sample/client-simulator cargo invocation; investigate and fix the `flex-odbc-server/flex_odbc_server` flake; update gate assertions, docs, and specs.
source: operator note (2027-01-02), CI speedup follow-ups after CI032 (PR #1247)
updated: 2027-01-02
---

- Function: ci
- Found by: operator, reviewing main CI run 53309881736 after CI032
- Observed: Rust tests (4m58) is the critical-path job. After the unit test wave it runs `Perf DLL transport parity` (3 s), `Proto schema compatibility guard` (18 s), and `TLS 307 tests` (40 s) sequentially. Build (debug) (2m29) runs `Build debug setup DLL` (35 s) and `Build test-harness, perf benchmark, Rust sample sidecar, and client simulator` (28 s) as separate cargo invocations. In the same run `flex-odbc-server/flex_odbc_server` failed its first attempt (15.0 s, exit 101) and passed on the serial retry (11.8 s).
- Expected: the tail steps overlap the unit test wave or each other without changing coverage or env isolation; Build (debug) compiles the setup DLL in the same cargo invocation as the harness/perf/sample/client-simulator packages without changing the staged artifacts; the `flex_odbc_server` flake is reproduced and fixed or documented; gate assertions and docs match.
- Needed: update `ci.yml` (`unit_test`, `build_debug`), `scripts/gate.ps1` assertions and self-tests, docs, and frozen specs; record the flake cause.
- Related held follow-up: move the deps cache save (`save-deps: 'true'`) from `build_debug` to `build_release`; held because Build (release) was slower on run 53252687807.
- Flake: flex_odbc_server failed once in main CI run 53309881736 (exit 101, 15.0 s) and passed on the serial retry (11.8 s; 111 tests, ~10-11.5 s single-threaded). Local reproduction attempts (39 full binary runs, 24 connected_session runs, 32 activity-restart runs including under build/test load) all passed. Best-supported hypothesis: under throttle-3 wave CPU contention a real-timer window closes late in the run, strongest candidate connected_session_activity_resets_the_connected_idle_timer (200 ms cap with ~100 ms slack), then reap_finished_tasks_removes_only_completed_entries (50 ms), idle_channel_is_closed_and_cleaned_up (100 ms), and the 100 ms call-deadline tests; documented here; a deterministic-wait fix in crates/flex-odbc-server/src/tests.rs is deferred because that file is outside this task's touches.
- PR: #1252
- Resolved (2027-01-02): unit_test runs the perf DLL parity, proto schema compatibility guard, and TLS 307 commands concurrently in one pwsh tail step after Unit tests and the elevated-runner assert, each child in its own process with only its own environment variable and any-failure exit; combining the debug setup DLL build with the harness/perf/Rust sample/client simulator cargo invocation was investigated and rejected because flex-odbc feature unification changes the setup DLL exports (full ODBC ABI instead of ConfigDSN/ConfigDSNW), so build_debug keeps flex-odbc-setup as its own cargo build -p flex-odbc-setup invocation alongside the four-package invocation, with the test DLL, dm-proxy, and staged artifacts unchanged; the flex_odbc_server flake is documented above; gate assertions (ci-unit-tests-tail-overlap, ci-build-debug-single-rust-build, ci033-server-flake-documented) and docs updated.
- Landed in: PR #1248 (item stays open for the follow-up work)
