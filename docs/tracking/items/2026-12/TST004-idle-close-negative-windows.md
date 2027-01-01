---
id: TST004-idle-close-negative-windows
kind: issue
state: resolved
status_text: resolved (2026-12-30, task Q4, PR #1115)
title: Idle-close negative windows and reconnect race never prove a close
date: 2026-12-27
track: testing
priority: medium
effort: M
rationale: Idle-close negative windows and reconnect race never prove a close
evidence: `test-harness/tests/grpc_idle_reuse.rs`
action: Assert the close actually happens after disconnect in the positive test (`idle_close_reopens_on_the_next_connect` already waits for `live_connections() == 0`), and in the race test assert at least one cycle observed a close (or use a deterministic clock/seam).
source: docs/testing/agreed-findings.md
plan: PT-30
updated: 2026-12-31
---

- **Evidence.** `test-harness/tests/grpc_idle_reuse.rs:112-122` (`stays_live`
  only checks `live_connections()` during a fixed window), `:178,206,242`
  (250–300 ms window with a 50 ms idle timeout), `:268-315`
  (`reconnect_racing_an_idle_close_loses_nothing`).
- **Claim vs proof.** `stays_live` claims to prove the idle close is prevented;
  it only observes `live_connections()` for 250–300 ms with a 50 ms idle
  timeout. `reconnect_racing_an_idle_close_loses_nothing` claims to exercise a
  reconnect racing an idle close but never asserts an idle close occurred.
- **Problem.** A bug that delays the idle close past the window passes the
  negative tests; the race test can pass without exercising the race.
- **Smallest proposed fix.** Assert the close actually happens after disconnect
  in the positive test (`idle_close_reopens_on_the_next_connect` already waits
  for `live_connections() == 0`), and in the race test assert at least one
  cycle observed a close (or use a deterministic clock/seam).
- **Scope.** One reviewable PR (`test-harness/tests/grpc_idle_reuse.rs`).
- **Status.** resolved.
- PR: #1115
- Resolved (2026-12-30, task Q4): `test-harness/tests/grpc_idle_reuse.rs`
  now proves the close in the positive test, in each negative test after
  removing its preventing condition (disconnect for the connected handle and
  in-flight request, a 50 ms control env for the zero timeout), and in the
  reconnect race test (cycle 0 waits for the close and the test asserts at
  least one cycle observed a close). Fixture commit `53985fa3`.
