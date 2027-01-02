---
id: CI027-ci-speedup-step2
kind: issue
state: resolved
status_text: resolved (2027-01-02, PR #1239)
title: CI speedup step 2: line-tables-only debug, cheaper waits, and dedup tests
date: 2027-01-01
track: ci
priority: medium
effort: M
rationale: debug test binaries carried full DWARF, Cargo cache keys ignored manifest and toolchain changes, ABI tests slept on fixed timers, the local perf warm-up child ran a full iteration set, and several tests duplicated existing coverage.
evidence: `Cargo.toml`, `.github/actions/cargo-cache/action.yml`, `.github/workflows/perf-benchmark.yml`, `scripts/gate.ps1`, `crates/flex-odbc-test-support/src/grpc_fixture.rs`, `sdk/abi-tests/tests/{common/mod.rs,connect.rs,catalog_type_info.rs,launch.rs,auth_abi.rs}`, `test-harness/tests/{grpc_conformance.rs,statement_streamed_output.rs}`, `tools/perf/src/lib.rs`.
action: set `[profile.dev] debug = "line-tables-only"`, hash `**/Cargo.toml` and `rust-toolchain.toml` into cache keys, replace fixed ABI sleeps with count-based report waits, tighten launch idle waits, cap the local perf warm-up child at one iteration, cache rcgen PKI material, drop duplicate tests, and fix a dangling indicator pointer.
source: operator note (2027-01-01)
updated: 2027-01-02
---

- Function: ci
- Found by: operator, reviewing CI and local gate runtimes
- Observed: debug test binaries carried full DWARF; Cargo cache keys hashed only `Cargo.lock`; ABI tests used fixed sleeps for report waits; the local perf warm-up child ran the full iteration set; duplicate auth ABI and retired `--grpc` flag tests existed; rcgen PKI was regenerated per fixture.
- Expected: smaller debug artifacts and correct cache invalidation; event-driven waits instead of fixed sleeps; a one-iteration warm-up child; no duplicate tests; cached PKI material; no undefined behavior in streamed-output tests.
- Needed: update `Cargo.toml`, cache action keys, gate self-tests, ABI waits, launch idle timings, perf warm-up args, test dedup, PKI cache, and the dangling indicator pointer.
- Resolved (2027-01-02): `[profile.dev] debug = "line-tables-only"`; cache keys hash `**/Cargo.lock`, `**/Cargo.toml`, and `rust-toolchain.toml`; ABI tests wait on report counts; launch idle waits tightened; local perf warm-up runs `--iterations 1 --warmup 0` (mock also `--skip-lob --scan-rows 1000`); rcgen PKI cached in a `OnceLock`; duplicate tests removed; `bind_integer_input` callers own the indicator buffer.
- PR: #1239
