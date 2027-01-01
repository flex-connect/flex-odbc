---
id: TST016-launch-echoed-material-timeout
kind: issue
state: resolved
status_text: resolved (2026-12-28, task TST016-launch-echoed-material-timeout, PR #1051)
title: Flaky launch_echoed_launch_material_is_redacted_in_the_diagnostic ABI test reports Timeout instead of NotReady
date: 2026-12-28
track: testing
priority: high
effort: S
rationale: The readiness deadline branch drops the child-exit result, so a child that exits at the deadline reports Timeout instead of NotReady.
evidence: `sdk/src/launcher.rs:1087-1093`, `sdk/abi-tests/tests/launch.rs:631`
action: When the readiness deadline expires after fail_launch, return DialFailure::ChildExited with the exit code and stderr tail if the child exited; return Deadline only for a live child. Add a deterministic unit test in sdk/src/launcher.rs.
updated: 2026-12-31
---

- Function: launcher readiness dial (flaky ABI test)
- Found by: CI flake in `launch_echoed_launch_material_is_redacted_in_the_diagnostic`
- Observed: When the child exits with code 7 right at the readiness deadline,
  `Entry::dial` calls `fail_launch` and discards its result, returning
  `DialFailure::Deadline`; `acquire` then reports `LaunchError::Timeout`
  ("the launched sidecar did not accept a connection within 10000 ms") instead
  of `LaunchError::NotReady` ("the launched sidecar did not become ready after
  3 attempts (exit code 7)"). The ABI test fails intermittently with missing
  "exit code 7".
- Expected: A child that has exited at the deadline is reported as
  `DialFailure::ChildExited` with its exit code and stderr tail so `acquire`
  retries and reports `NotReady`; `DialFailure::Deadline` is returned only when
  the child is still alive.
- Needed: Fix the deadline branch in `sdk/src/launcher.rs` and add a
  deterministic unit test covering the deadline-vs-child-exit race.
- Task: TST016-launch-echoed-material-timeout
- PR: #1051
- Resolved (2026-12-28, task TST016-launch-echoed-material-timeout): the readiness deadline branch in
  `Entry::dial` now reaps the spawned child and returns
  `DialFailure::ChildExited` with its exit code and stderr tail when the child
  has already exited, leaving `DialFailure::Deadline` for a live child;
  `acquire` carries that diagnostic into `NotReady`. Deterministic unit tests
  cover both branches, and the ABI test assertions are unchanged.
