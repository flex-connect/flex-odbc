---
id: TST003-fixed-sleep-synchronization
kind: issue
state: resolved
status_text: resolved (2026-12-29, task Q3, PR #1095)
title: Fixed sleeps used as synchronization with mock or worker
date: 2026-12-27
track: testing
priority: medium
effort: M
rationale: Fixed sleeps used as synchronization with mock or worker
evidence: `test-harness/tests`, `sdk/abi-tests/tests`
action: Replace fixed sleeps with report/state polling (`wait_for_report`, `process_exited`, `wait_for_live`) or the mock's release-file protocol.
source: docs/testing/agreed-findings.md
plan: PT-30
updated: 2026-12-31
---

- **Evidence.** `test-harness/tests/ipc_deadline.rs:579` (`sleep(200 ms)`
  before cancelling a queued statement); `test-harness/tests/teardown_deadline.rs:249`
  (`sleep(MOCK_HOLD)` 2 s); `test-harness/tests/statement_get_type_info.rs:1359`
  (`sleep(2 s)`), `:1396` (`sleep(800 ms)`), `:1445` (`sleep(200 ms)`);
  `test-harness/tests/stmt_state_conformance.rs:1724,1804` (`sleep(MOCK_HOLD)`);
  `sdk/abi-tests/tests/timeouts.rs:366` (`sleep(300 ms)` before freeing a spare
  statement).
- **Claim vs proof.** Tests use fixed sleeps to synchronize with the mock or a
  worker; they claim the state is ready after the sleep.
- **Problem.** Under load the sleep can be too short (race) or too long (slow
  suite). In `sdk/abi-tests/tests/timeouts.rs:366` the test can pass vacuously
  if the request has not reached the mock before the free; in
  `ipc_deadline.rs:579` and `statement_get_type_info.rs:1445` the cancel can
  miss the queued statement.
- **Smallest proposed fix.** Replace fixed sleeps with report/state polling
  (`wait_for_report`, `process_exited`, `wait_for_live`) or the mock's
  release-file protocol.
- **Scope.** One reviewable PR (`test-harness/tests/ipc_deadline.rs`,
  `test-harness/tests/teardown_deadline.rs`,
  `test-harness/tests/statement_get_type_info.rs`,
  `test-harness/tests/stmt_state_conformance.rs`,
  `sdk/abi-tests/tests/timeouts.rs`).
- **Status.** resolved.
- PR: #1095
- Resolved (2026-12-29, task Q3): replaced the fixed sleeps with mock report
  polling (`hold released <op>`), statement-state polling, and the mock's
  release-file protocol, keeping every SQLSTATE and return-code assertion.
  `sdk/abi-tests/tests/timeouts.rs` already waited for the `async-hold entered
  exec_direct` report. The residual pre-enqueue observable race in the two
  queued-cancel tests is deferred as
  `CON013-q3-queued-cancel-observable-race`.
