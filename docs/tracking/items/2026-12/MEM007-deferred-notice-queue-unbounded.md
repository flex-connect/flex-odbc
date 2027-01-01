---
id: MEM007-deferred-notice-queue-unbounded
kind: issue
state: resolved
status_text: resolved (2026-12-30, task M7, PR #1145)
title: `Sidecar.deferred` is an unbounded `VecDeque<DeferredNotice>`; teardowns racing one long query queue without a cap.
date: 2026-12-27
track: memory
priority: low
effort: M
rationale: `Sidecar.deferred` is an unbounded `VecDeque<DeferredNotice>`; teardowns racing one long query queue without a cap.
evidence: `sidecar.rs`
action: Cap the deque (for example drop the oldest or coalesce per connection/statement) and report the dropped notice. One file.
source: docs/memory/agreed-findings.md
plan: PT-08, PT-25
updated: 2026-12-31
---

**Evidence (allocation/retention edge).** `Sidecar.deferred:
Mutex<VecDeque<DeferredNotice>>` (`sdk/src/sidecar.rs:226`). `notify` pushes a
`DeferredNotice` (a `Request` plus a boxed reporter) whenever the single data
slot is busy (`:556-566`); there is no cap or drop policy. `flush_deferred`
pops and writes in order, dropping the notice and invoking its reporter on a
write error (`:579-597`); a failed flush drops the current notice and returns,
leaving the rest queued. `Drop for Sidecar` drops the deque (`:1122-1126`).

**Release edges.** Flushed on the next slot acquisition (`:569`), dropped on
sidecar shutdown/drop (`:1122-1126`). A failed flush drops the notice.

**Proof status.** `code-path` — the push edge, the flush/drop edges, and the
absence of a cap are read from control flow.

**Problem.** Teardowns racing one long query queue without bound; each entry
holds a request body and a boxed closure.

**Smallest fix (one PR).** Cap the deque (for example drop the oldest or
coalesce per connection/statement) and report the dropped notice. One file.

**Scope.** One reviewable PR. **Status:** open.

- PR: #1145
- Resolved (2026-12-30, task M7): `Sidecar.deferred` is capped at `MAX_DEFERRED_NOTICES = 64` (`sdk/src/sidecar.rs`); a notice queued at cap drops the oldest and reports it through the existing reporter/diagnostic path (`08S01` on the environment), with unit tests `deferred_queue_cap_drops_oldest_and_reports_it` and `dropped_deferred_notice_records_08s01_on_the_environment` and fixture `test-harness/tests/deferred_queue_cap.rs`.
