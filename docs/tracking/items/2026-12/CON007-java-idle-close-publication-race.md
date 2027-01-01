---
id: CON007-java-idle-close-publication-race
kind: issue
state: resolved
status_text: resolved (2026-12-31)
title: Java `scheduleIdleClose` `future[0]` publication race
date: 2026-12-27
track: concurrency
priority: low
effort: M
rationale: Java `scheduleIdleClose` `future[0]` publication race
evidence: `samples/java-sample`
action: Use an `AtomicReference<ScheduledFuture<?>>` (or a holder with a volatile field) and cancel via it.
source: docs/concurrency/agreed-findings.md
plan: PT-29
updated: 2026-12-31
---

- **Evidence.** `samples/java-sample/src/main/java/dev/flexconnect/odbc/server/GrpcServer.java:249-265`.
- **Interleaving.** `scheduleIdleClose` schedules the task
  (`scheduleWithFixedDelay`, 10 ms initial delay, `IDLE_RECHECK_MILLIS`), then
  assigns `future[0]` (`:250-265`); the task reads/writes `future[0]` at
  `:261-262` from the scheduler thread without synchronization. If the task
  runs before the assignment, `future[0]` is null and the task does not cancel
  itself.
- **Consequence.** The periodic idle task keeps running every 10 ms after
  closing the session; `idleTasks` retains a stale future.
- **Problem.** Unsynchronized publication of the `future[0]` array element
  across threads.
- **Smallest proposed fix.** Use an `AtomicReference<ScheduledFuture<?>>` (or
  a holder with a volatile field) and cancel via it.
- **Measurement.** Reproduce with a Java test (e.g. in `GrpcServerTest`) that
  sets the initial delay to 0 ms (or a stress loop) and asserts the task
  cancels itself; run
  `mvn -B -f samples/java-sample/pom.xml test -Dtest=GrpcServerTest` (full
  Java tier: `mvn -B -f samples/java-sample/pom.xml verify`). Threshold: the
  task must stop within one period (`IDLE_RECHECK_MILLIS`, 10 ms) after close.
  Not run by this audit.
- **Scope.** One reviewable PR (`samples/java-sample`).
- **Status.** open.

- Resolved (2026-12-31): `IdleCloser` publishes the `ScheduledFuture` through an `AtomicReference` (`samples/java-sample/src/main/java/dev/flexconnect/odbc/server/GrpcServer.java:202-232`); after scheduling, if the task already closed the slot, the returned future is cancelled and is not left in `idleTasks`; test `idleTaskCancelsItselfWhenItRunsBeforeTheFutureIsPublished` (`samples/java-sample/src/test/java/dev/flexconnect/odbc/server/GrpcServerTest.java:1095`).
