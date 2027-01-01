---
id: TST005-pending-replay-asserts-is-err
kind: issue
state: resolved
status_text: resolved (2026-12-30, task Q5, PR #1117)
title: `PENDING_REPLAY` test asserts only `is_err()`, not the deviation
date: 2026-12-27
track: testing
priority: medium
effort: M
rationale: `PENDING_REPLAY` test asserts only `is_err()`, not the deviation
evidence: `test-harness/tests/function_baseline_replay.rs`
action: Assert the error is a step mismatch (the step-mismatch error starts with `scenario '<name>':`; runner errors do not) and record/compare the failing step's SQLSTATE/return against the documented deviation; optionally add a structured expected-failure field to `PENDING_REPLAY`.
source: docs/testing/agreed-findings.md
plan: PT-30
updated: 2026-12-31
---

- **Evidence.** `test-harness/tests/function_baseline_replay.rs:105-128`
  (`explicit_pending_entries_still_fail_replay` asserts only
  `replayed.is_err()` at `:121-126`);
  `test-harness/src/function_baseline_replay.rs:1036-1104` (`replay_scenario`
  returns `Err` for both a step mismatch and a runner error).
- **Claim vs proof.** The test claims every `PENDING_REPLAY` entry still fails
  for its documented deviation; it asserts only `replayed.is_err()`.
- **Problem.** A pending scenario that fails for a new/different reason (or a
  runner error) still passes; the documented deviation is not verified.
- **Smallest proposed fix.** Assert the error is a step mismatch (the
  step-mismatch error starts with `scenario '<name>':`; runner errors do not)
  and record/compare the failing step's SQLSTATE/return against the documented
  deviation; optionally add a structured expected-failure field to
  `PENDING_REPLAY`.
- **Scope.** One reviewable PR (`test-harness/tests/function_baseline_replay.rs`,
  `test-harness/src/function_baseline_replay.rs`).
- **Status.** resolved.
- PR: #1117
- Resolved (2026-12-30, task Q5): `explicit_pending_entries_still_fail_replay`
  now asserts the failure is a step mismatch (the error starts with
  `scenario '<name>':` and carries a failing step, not a runner error) and
  compares the failing step's call, return code, and SQLSTATE against a
  structured expected failure on every `PENDING_REPLAY` entry. The mock
  sidecar models the seven-column IRD query so the five IRD entries reach
  their documented LengthPtr deviation; `bind_parameter_execute_output_guid`
  stays pending with its documented SQLExecute/SQL_ERROR/HY000 failure.
  Fixture commits `ab4e5476`, `1386cb66`, and `a11754ba`.
