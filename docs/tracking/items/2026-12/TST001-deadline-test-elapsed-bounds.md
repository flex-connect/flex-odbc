---
id: TST001-deadline-test-elapsed-bounds
kind: issue
state: resolved
status_text: resolved (2026-12-29, task Q1, PR #1071)
title: Deadline tests assert elapsed bounds only 1–1.8x the deadline
date: 2026-12-27
track: testing
priority: high
effort: M
rationale: Deadline tests assert elapsed bounds only 1–1.8x the deadline
evidence: `test-harness/tests`, `sdk/abi-tests/tests`
action: Raise the elapsed bounds to a generous multiple of the deadline (e.g., 5–10x) or assert the deadline via a deterministic clock/seam; keep the SQLSTATE and return-code assertions.
source: docs/testing/agreed-findings.md
plan: PT-30
updated: 2026-12-31
---

- **Evidence.** `test-harness/tests/ipc_deadline.rs:389` (`< 1800 ms` for a 1 s
  query timeout), `:452` (`< 1 s` for a 1 s teardown deadline), `:493`
  (`< 1800 ms`), `:519` (`< 600 ms` for a prompt `HY010`), `:92` (100 ms mock
  delay under a 2 s login deadline); `test-harness/tests/teardown_deadline.rs:26`
  (`UNDER_THE_FIXED_DEADLINE` 1500 ms), `:29` (`UNDER_THE_ATTRIBUTE_DEADLINE`
  1800 ms); `test-harness/tests/server_bounds.rs:318` (`< 1500 ms`), `:342`
  (`< 600 ms`); `test-harness/tests/grpc_conformance.rs:576` (1600 ms stub delay
  under a 1 s query timeout); `test-harness/tests/auth_wire.rs:1186,1208`
  (`>= 150 ms && < 2 s` for a 200 ms timeout);
  `sdk/abi-tests/tests/timeouts.rs:377` (`< 1 s`);
  `sdk/abi-tests/tests/launch.rs:620` (`< 15 s`), `:667` (20 s wait);
  `test-harness/tests/oauth_flows.rs:1781` (`>= 300 ms && < 2 s` for a 400 ms
  deadline).
- **Claim vs proof.** The tests claim to prove a 1 s (or 500 ms) deadline
  fires; they assert `elapsed` below a bound only 1–1.8x the deadline.
- **Problem.** Under parallel load a correct implementation can exceed the
  bound and fail spuriously. Repo memory records deadline tests and
  `launch_echoed_launch_material` flaking under parallel load. The SQLSTATE
  assertions already prove the deadline fired; the tight elapsed bound adds
  flake risk without adding proof.
- **Smallest proposed fix.** Raise the elapsed bounds to a generous multiple of
  the deadline (e.g., 5–10x) or assert the deadline via a deterministic
  clock/seam; keep the SQLSTATE and return-code assertions.
- **Scope.** One reviewable PR (`test-harness/tests/ipc_deadline.rs`,
  `test-harness/tests/teardown_deadline.rs`,
  `test-harness/tests/server_bounds.rs`,
  `test-harness/tests/grpc_conformance.rs`, `test-harness/tests/auth_wire.rs`,
  `test-harness/tests/oauth_flows.rs`, `sdk/abi-tests/tests/timeouts.rs`,
  `sdk/abi-tests/tests/launch.rs`).
- **Status.** resolved.
- PR: #1071
- Resolved (2026-12-29, task Q1): raised the elapsed bounds to 5-10x the
  deadline or replaced them with deterministic seams, keeping every SQLSTATE
  and return-code assertion. ABI tests: the free-statement promptness test now
  uses `async-hold-exec-direct` with a release file and a 5 s bound, the
  launch redaction bound is 50 s, and the stderr-flood wait is 100 s.
