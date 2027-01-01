---
id: ARC033-deferred-teardown-notice-flush
kind: issue
state: resolved
status_text: resolved (2026-12-28, task refactor-f33-deferred-notices, PR #1030)
title: Deferred teardown notices flush only when a later request or notice takes the slot; an idle session keeps them queued
date: 2026-12-27
track: architecture
priority: low
effort: M
rationale: Deferred teardown notices flush only when a later request or notice takes the slot; an idle session keeps them queued
evidence: `sdk/src/sidecar.rs`
action: flush deferred notices when the slot frees (for example from the slot guard's drop or a short background task), or document that the notice is delivered on the next request.
source: docs/architecture/agreed-findings.md
plan: PT-08, PT-26
updated: 2026-12-28
---

- Evidence:
  - `sdk/src/sidecar.rs:548-571` (`notify`) uses `try_acquire`; when the slot is
    busy it pushes a `DeferredNotice` (`:556-566`) and returns
    `NotifyOutcome::Deferred`.
  - `sdk/src/sidecar.rs:439-441` flushes deferred notices only when a later
    request takes the slot; `:568-569` flushes only when a later notice takes
    the slot; `:579-597` (`flush_deferred`) has no timer or background caller.
  - Tests at `:2186` and `:2267` cover delivery on the next request.
- Problem: if nothing else runs after a deferred `free_stmt`/`disconnect`
  notice, the notice stays queued indefinitely. The sidecar keeps the
  statement/connection state until the next request or notice.
- Smallest fix: flush deferred notices when the slot frees (for example from
  the slot guard's drop or a short background task), or document that the
  notice is delivered on the next request.
- Scope: one PR in `sdk/src/sidecar.rs` plus a test.
- Classification: teardown / deferred notice (judgment call).
- Counter-round: accepted (low) from the Grok review reconciliation (Grok Minor
  2); re-verified at `b91f730c`.
- Status: open (low).
- Resolved (2026-12-28, task refactor-f33-deferred-notices, PR #1030): `SlotFlushGuard` flushes deferred notices when the round-trip slot releases.
