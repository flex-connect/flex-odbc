---
id: TST015-dm-proxy-no-tests
kind: issue
state: resolved
status_text: resolved (2026-12-30, task Q15, PR #1147)
title: `tools/dm-proxy` is built in CI but has no tests
date: 2026-12-27
track: testing
priority: low
effort: M
rationale: `tools/dm-proxy` is built in CI but has no tests
evidence: `tools/dm-proxy`
action: Add unit tests for `env_or`/`log_path`/ `shim_diag_fields` and a smoke test that the DLL forwards a call.
source: docs/testing/agreed-findings.md
plan: PT-30
updated: 2026-12-31
---

- **Evidence.** `tools/dm-proxy/src/lib.rs:1-60` (no `#[test]`/`#[cfg(test)]`);
  `.github/workflows/ci.yml:285` (built in CI).
- **Claim vs proof.** `tools/dm-proxy` is built in CI but has no tests; its
  env/log/forwarding logic is unverified.
- **Problem.** A bug in the diagnostic tool can mislead DM debugging.
- **Smallest proposed fix.** Add unit tests for `env_or`/`log_path`/
  `shim_diag_fields` and a smoke test that the DLL forwards a call.
- **Scope.** One reviewable PR (`tools/dm-proxy`).
- **Status.** open.
- PR: #1147
- Resolved (2026-12-30, task Q15): `tools/dm-proxy/src/lib.rs` now has unit
  tests for `env_or`, `log_path`, and `shim_diag_fields`, a `SQLGetDiagField`
  shim test, and a hermetic forwarding smoke test that compiles a fixture
  target cdylib with `rustc` and checks the forwarded `SQLAllocEnv` call and
  log line; `cargo test --manifest-path tools/dm-proxy/Cargo.toml` passes
  10/10.
