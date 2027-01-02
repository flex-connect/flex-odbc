---
id: CI028-ci-speedup-step3
kind: issue
state: resolved
status_text: resolved (2027-01-02, PR pending)
title: CI speedup step 3: run test binaries in parallel processes
date: 2027-01-02
track: ci
priority: medium
effort: M
rationale: unit_test, abi_test, and conformance each ran one sequential `cargo test` process per package, so independent test binaries never overlapped, while the local gate used a separate in-script runner that could drift from CI.
evidence: `.github/workflows/ci.yml` (`unit_test`, `abi_test`, `conformance`, `scripts_selftest`), `scripts/run-test-binaries.ps1`, `scripts/test.ps1`, `scripts/gate.ps1`, `DEVELOPMENT.md`, `BUILD.md`.
action: add a shared test-binary runner with a throttle-3 parallel wave, a serial tail for timing-sensitive binaries, env scoping, per-binary auth cache roots, and a doc-test guard; route CI and the local gate through it; keep special-env steps explicit; update gate self-tests and docs.
source: operator note (2027-01-01)
updated: 2027-01-02
---

- Function: ci
- Found by: operator, reviewing CI and local gate runtimes
- Observed: CI ran each package's test binaries sequentially under one `cargo test` invocation (`unit_test` had six package steps, `abi_test` and `conformance` had one each); `scripts/test.ps1 -Parallel` had its own harness discovery and per-package cargo jobs, so local and CI ordering, throttling, and environment scoping could drift.
- Expected: CI and the local gate run the same runner; each test binary is its own process with `--test-threads=1`; independent binaries run in a throttled parallel wave (default 3) and a named serial tail runs one at a time; failures are reported after all jobs finish; auth/oauth binaries get isolated cache roots; inherited test-DLL, proto-base, and real-TLS variables do not leak into jobs; doc tests cannot be silently skipped.
- Needed: add `scripts/run-test-binaries.ps1` with `-SelfTest`; route `unit_test`, `abi_test`, and `conformance` through it; add it to `scripts_selftest`; rewrite `test.ps1` `Invoke-TestTiers` to call it; update `gate.ps1` script self-test plan, CI assertions, and throttle defaults; document the runner and update the CI specs.
- Resolved (2027-01-02): `scripts/run-test-binaries.ps1` discovers compiler-artifact test binaries, runs the parallel wave at throttle 3 and the serial tail at throttle 1 with per-binary logs, package-root working directories, 900 s/1200 s timeouts, process-tree kill exit 124, failure collection, env stripping, per-binary `FLEX_ODBC_OAUTH_CACHE_ROOT`, and a doc-test guard; `unit_test`, `abi_test`, `conformance`, and `test.ps1 -Parallel` use it; `export_table` stays in the ABI parallel wave against the test DLL and the release-DLL pre-step remains; perf parity, proto schema compatibility, and TLS 307 stay explicit steps; gate self-tests and docs updated.
- PR: pending (PR number filled after the PR opens)
