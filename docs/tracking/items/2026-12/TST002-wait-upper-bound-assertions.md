---
id: TST002-wait-upper-bound-assertions
kind: issue
state: resolved
status_text: resolved (2026-12-29, task Q2, PR #1107)
title: 2 s `WAIT` upper bounds on local fails-fast/cancel assertions
date: 2026-12-27
track: testing
priority: medium
effort: M
rationale: 2 s `WAIT` upper bounds on local fails-fast/cancel assertions
evidence: `test-harness/tests`, `test-harness/src/grpc_conformance.rs`
action: Raise the promptness ceiling to a generous value (e.g., 10 s) or use a deadline-based wait; keep the SQLSTATE assertions.
source: docs/testing/agreed-findings.md
plan: PT-30
updated: 2026-12-31
---

- **Evidence.** `test-harness/src/grpc_conformance.rs:55` (`WAIT` = 2 s);
  `test-harness/tests/transport_runtime.rs:123,160,216,261`;
  `test-harness/tests/grpc_conformance.rs:354,423,490,536,643,981,994`;
  `test-harness/tests/oauth_flows.rs:1583,1646,1732,3165,3193`;
  `test-harness/tests/grpc_idle_reuse.rs:250` (`recv_timeout(WAIT)`).
- **Claim vs proof.** Fails-fast/cancel tests claim a local call returns
  promptly; they assert `elapsed < WAIT` where `WAIT` is 2 s.
- **Problem.** A 2 s ceiling on a local call can flake on a loaded runner; the
  tests already assert the SQLSTATE/return code, so the elapsed bound is a
  secondary promptness check.
- **Smallest proposed fix.** Raise the promptness ceiling to a generous value
  (e.g., 10 s) or use a deadline-based wait; keep the SQLSTATE assertions.
- **Scope.** One reviewable PR (`test-harness/tests/transport_runtime.rs`,
  `test-harness/tests/grpc_conformance.rs`,
  `test-harness/tests/oauth_flows.rs`,
  `test-harness/tests/grpc_idle_reuse.rs`).
- **Status.** resolved.
- PR: #1107
- Resolved (2026-12-29, task Q2): raised `WAIT` from 2 s to 10 s in
  `test-harness/src/grpc_conformance.rs` and `test-harness/tests/oauth_flows.rs`,
  and made `join_bounded` in `transport_runtime.rs` use `WAIT`; SQLSTATE and
  return-code assertions kept.
