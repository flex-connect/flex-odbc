---
id: CON003-cancel-queued-no-wake
kind: issue
state: resolved
status_text: resolved (2026-12-29, task feat-t3-cancel-queued-wakeup, PR #1109)
title: `cancel_queued` sets the flag without waking the slot waiter
date: 2026-12-27
track: concurrency
priority: medium
effort: M
rationale: `cancel_queued` sets the flag without waking the slot waiter
evidence: `sdk/src/session.rs`, `sdk/src/sidecar.rs`
action: Have `cancel_queued` notify `Slot.available` and have `acquire_until` check the queued entry's cancelled flag in its wait loop (or wait on a combined condvar), returning `Cancelled` promptly.
source: docs/concurrency/agreed-findings.md
plan: PT-29
updated: 2026-12-31
---

- **Evidence.** `sdk/src/session.rs:337-361,531-541`; `sdk/src/sidecar.rs:429-436`.
- **Interleaving.** Thread A holds the data slot (a long query/connect). Thread
  B's request is queued in `Slot::acquire_until` (`session.rs:337-361`),
  waiting on `Slot.available`. Thread C calls `SQLCancel`/`SQLCancelHandle`
  targeting B; `Session::cancel_queued` (`session.rs:531-541`) sets the queued
  entry's `cancelled` flag but does not notify `Slot.available`. B stays in
  `wait_timeout_recover` until A releases the slot or B's deadline (the
  transport backstop, 300 s, when the operation has no ODBC deadline). Only
  then does `request_as` check `queued.is_cancelled()` (`sidecar.rs:431`) and
  return `Cancelled` (HY008).
- **Consequence.** A cancelled queued request is not "tripped in place" as
  `.claude/rules/odbc-connect.md:59-61` requires; it can hang behind a long
  query for the query duration or the 300 s backstop. The cancel returns
  `SQL_SUCCESS`.
- **Problem.** `cancel_queued` sets the flag without waking the slot waiter;
  `acquire_until` does not observe the flag.
- **Smallest proposed fix.** Have `cancel_queued` notify `Slot.available` and
  have `acquire_until` check the queued entry's cancelled flag in its wait
  loop (or wait on a combined condvar), returning `Cancelled` promptly.
- **Scope.** One reviewable PR (`sdk/src/session.rs`, `sdk/src/sidecar.rs`).
  Related to architecture ARC048 (fixed); this is a residual gap in that fix.
- **Status.** resolved.

- PR: #1109
- Resolved (2026-12-29, task feat-t3-cancel-queued-wakeup): `Session::cancel_queued` collects the matched queued flags, releases the entries lock, and stores them and notifies `Slot.available` under the slot state lock; `Slot::acquire_until` checks the queued flag under that same lock before claiming, drops its ticket with `notify_all`, and returns `Cancelled` (HY008) promptly; `Sidecar::request_as` passes the marker's shared flag (or the pre-reopen marker) into the wait; the cancel still reports `SQL_SUCCESS` and writes no frame.

- Task: feat-t3-cancel-queued-wakeup
