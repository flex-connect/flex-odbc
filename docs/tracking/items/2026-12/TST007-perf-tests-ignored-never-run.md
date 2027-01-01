---
id: TST007-perf-tests-ignored-never-run
kind: issue
state: resolved
status_text: resolved (2026-12-30, task Q7, PR #1167)
title: Two `tools/perf` tests are `#[ignore]` and never run
date: 2026-12-27
track: testing
priority: low
effort: M
rationale: Two `tools/perf` tests are `#[ignore]` and never run
evidence: `tools/perf/src/report.rs`, `tools/perf/tests/mock_acceptance.rs`
action: Add a CI step that runs them with the required environment (checked-in Java/H2 baseline; `FLEX_ODBC_DLL` test-trust-roots DLL) or document them as manual.
source: docs/testing/agreed-findings.md
plan: PT-30
updated: 2026-12-31
---

- **Evidence.** `tools/perf/src/report.rs:1569` (`#[ignore = "requires the
  checked-in Java/H2 baseline committed after implementation"]`);
  `tools/perf/tests/mock_acceptance.rs:1500` (`#[ignore]`); no CI command runs
  `cargo test -p flex-odbc-perf` (`.github/workflows/ci.yml:561-578,968`).
- **Claim vs proof.** The two tests claim Java/H2 baseline and DLL-trust-roots
  parity; their assertions never execute in CI.
- **Problem.** Even if Q6 adds `cargo test -p flex-odbc-perf`, these two tests
  remain unrun; the Java/H2 baseline and DLL-trust-roots parity assertions are
  unverified.
- **Smallest proposed fix.** Add a CI step that runs them with the required
  environment (checked-in Java/H2 baseline; `FLEX_ODBC_DLL` test-trust-roots
  DLL) or document them as manual.
- **Scope.** One reviewable PR (`tools/perf/src/report.rs`,
  `tools/perf/tests/mock_acceptance.rs`, `.github/workflows/ci.yml`).
- **Status.** resolved.
- PR: #1167
- Resolved (2026-12-30, task Q7): `report.rs::java_h2_baseline_is_valid` is no
  longer `#[ignore]` and runs in CI's `Perf benchmark tests` step;
  `mock_acceptance.rs::fetch_scan_rows` frees the statement before
  `SQLDisconnect`, and `dll_transport_parity` fails when `FLEX_ODBC_DLL` is
  unset. CI's `Unit tests` job downloads the `flex-odbc-debug-binaries`
  artifact from `Build (debug)` and runs the parity test with `FLEX_ODBC_DLL`
  pointed at `flex_odbc_test.dll`. The phase-0 perf specs are updated to
  match.
