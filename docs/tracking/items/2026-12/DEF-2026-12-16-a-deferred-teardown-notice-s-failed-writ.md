---
id: DEF-2026-12-16-a-deferred-teardown-notice-s-failed-writ
kind: def
state: resolved
status_text: resolved (2026-12-19, 10-deferred-teardown-notice-failure)
title: A deferred teardown notice's failed write is not visible to the application
date: 2026-12-16
track: cross-cutting
order: 85
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: cross-cutting
- Found by: reviewer, after the `10-call-lifetime` implementation.
- Observed: `Sidecar::notify` returns `Deferred` when the data slot is busy and
  writes the frame when the slot frees. The caller has already returned, so a
  failed write of the deferred frame cannot be reported on its handle; the
  sidecar may retain the cursor or connection until the session ends. The
  failure is logged to stderr.
- Expected: Part 5's "make a failed release observable" holds for a notice sent
  while the slot is free (`send_notice` returns `Failed` and the environment
  records `08S01`); the deferred path is best-effort by design.
- Needed: if a stronger guarantee is wanted, add a one-shot flush at slot
  release that records the failure on the environment, or a session-level
  teardown report.
- Resolved: task `10-deferred-teardown-notice-failure`: a deferred teardown
  notice carries its frame name and an environment failure reporter; when
  `Sidecar::flush_deferred`'s write fails it records the same `08S01`
  diagnostic on the environment handle (frame name and error) and keeps the
  stderr log, while a successful deferred write records nothing. Notice order
  and the non-blocking `NotifyOutcome::Deferred` return are unchanged.
