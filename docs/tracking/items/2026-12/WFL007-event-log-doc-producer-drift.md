---
id: WFL007-event-log-doc-producer-drift
kind: issue
state: resolved
status_text: resolved (2026-12-30, task W7, PR #1158)
title: one emitted event is undocumented, one documented event has no producer, and `blocked` producers are misattributed
date: 2026-12-27
track: workflow
priority: low
effort: M
rationale: one emitted event is undocumented, one documented event has no producer, and `blocked` producers are misattributed
evidence: event table + runner writers
action: add `pr-conflict-unverified` and the runner-side `blocked` producers to the table; either emit `runner-reloaded` in `Update-RunnerScript` or remove it from `docs/queue-lanes.md:867-870`.
source: docs/workflow/agreed-findings.md
plan: PT-20
updated: 2026-12-31
---

- Evidence: `docs/queue-progress.md:67-105` and `docs/queue-lanes.md:867-870`.
  `pr-conflict-unverified` is emitted at `scripts/queue-runner.ps1:3527` but is
  absent from the table; `runner-reloaded` is documented but
  `Update-RunnerScript:1784-1806` never appends it; `Get-EventLogFields:445-446`
  maps `implemented`/`reviewed` that no production writer emits;
  `Block-Exhausted:1547-1557` blocks with no `blocked` progress event; the
  pre-claim and architect-block paths write `blocked` at `:7681` and `:7789`
  although `docs/queue-progress.md:103` attributes `blocked` to queue-control
  (`:100` already attributes a runner operator block, so the table is
  internally inconsistent).
- Problem: the documented event table does not match the code's writers and
  consumers.
- Smallest fix: add `pr-conflict-unverified` and the runner-side `blocked`
  producers to the table; either emit `runner-reloaded` in `Update-RunnerScript`
  or remove it from `docs/queue-lanes.md:867-870`.
- Scope: one PR (event-table docs, plus an emit-or-remove decision in
  `scripts/queue-runner.ps1` if chosen).
- Status: still open (partial; run 2 re-verified: `pr-conflict-unverified` added
  at `docs/queue-progress.md:126` and `blocked` both at `:144`; remaining:
  `sub-item-excluded` absent from the table (`scripts/queue-control.ps1:1154`;
  `docs/queue-lanes.md:719`), `runner-reloaded` has no producer
  (`scripts/queue-runner/task-state.ps1:379`), `implemented`/`reviewed`
  mappings have no writer (`scripts/queue-runner/task-state.ps1:79-80`),
  `Block-Exhausted` writes no `blocked` event
  (`scripts/queue-runner/lane-loop.ps1:130-141`)).
- Queued as: task W7 (branch `feat/w7-event-table-residual`, lane 2); the task
  chooses the docs-only reconcile (remove the writerless event) rather than
  adding a code writer.
- PR: #1158
- Resolved (2026-12-30, task W7): `docs/queue-progress.md` adds the
  `sub-item-excluded` row (queue-control `-ExcludeSubItem`, operator/ready),
  the `implemented`/`reviewed` rows (architect `-Checkpoint` stage
  transitions), and the `codeowners-merge-refused`, `fixture-freeze-blocked`,
  and `reviewer-tree-violation` rows; documents the reader-only legacy
  `runner-reloaded` boundary; and confirms the `blocked` row covers the
  attempts-exhausted status-only block (`Block-Exhausted`, stale-claim
  reclaim, `Set-TaskFailure`, and the delivery failure path).
  `docs/queue-lanes.md` notes the legacy `runner-reloaded` boundary in the
  identical-delivery guard. No code change.
