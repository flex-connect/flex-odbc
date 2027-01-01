---
id: CON009-reserve-notice-bypasses-stop-claim
kind: issue
state: resolved
status_text: resolved (2026-12-28, task refactor-t9-reserve-notice-stop-claim, PR #1036)
title: `Channel::reserve_notice` bypasses `stop_claim`
date: 2026-12-27
track: concurrency
priority: low
effort: M
rationale: `Channel::reserve_notice` bypasses `stop_claim`
evidence: `sdk/src/odbc/handles/channel.rs`
action: `reserve_notice` returns `NoSession` when `stop_claim` is set (or `claim_process_stop` re-checks `in_flight` after setting the claim and releases if a notice started).
source: docs/concurrency/agreed-findings.md
plan: PT-29
updated: 2026-12-28
---

- **Evidence.** `sdk/src/odbc/handles/channel.rs:163-177,395-404,420-450`.
- **Interleaving.** The launcher idle loop calls `claim_process_stop` (sets
  `stop_claim` when `in_flight == 0 && connected == 0`, `:395-404`). A
  concurrent `notify_on` (e.g., `free_connect` on DBC free) calls
  `reserve_notice` (`:163-177`), which ignores `stop_claim`, sees `Open`,
  increments `in_flight`, and sends the notice. `close_for_process_stop`
  (`:432-449`) does not re-check `in_flight`; it replaces the state with
  `IdleClosed` and shuts the sidecar down while the notice is in flight.
- **Consequence.** The teardown notice is lost and a spurious `08S01` teardown
  failure is recorded on the environment handle.
- **Problem.** `reserve_notice` bypasses the process-stop claim.
- **Smallest proposed fix.** `reserve_notice` returns `NoSession` when
  `stop_claim` is set (or `claim_process_stop` re-checks `in_flight` after
  setting the claim and releases if a notice started).
- **Scope.** One reviewable PR (`sdk/src/odbc/handles/channel.rs`).
- **Status.** open.

- Resolved (2026-12-28, task refactor-t9-reserve-notice-stop-claim, PR #1036): `reserve_notice` returns `NoSession` when `stop_claim` is set.

- Task: refactor-t9-reserve-notice-stop-claim
