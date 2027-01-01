---
id: WFL033-queue-monitor-repair-gaps
kind: issue
state: resolved
status_text: resolved (2026-12-29, task W33, PR #1092)
title: queue-monitor cannot repair replay-induced fixture-freeze and reviewer-tree blocks
date: 2026-12-29
track: workflow
priority: medium
effort: M
rationale: settled blocked tasks with a replay-induced fixture-freeze guard block or a clean reviewer-tree violation are recoverable without an agent, but the monitor only spawns queue-repair, which cannot mutate the queue or rewrite history.
evidence: `scripts/queue-monitor.ps1`, `scripts/queue-control.ps1`, `scripts/queue-runner/delivery.ps1`, `scripts/check-fixture-freeze.ps1`, `docs/queue-lanes.md`
action: add a mechanical pre-repair path in `scripts/queue-monitor.ps1` that verifies the replay SHA mapping and fixture-freeze check or the clean reviewer-tree tip, then calls `queue-control.ps1 -MarkReady <id>`, falling through to queue-repair on any refusal.
source: operator note (2026-12-29)
updated: 2026-12-31
---

- Evidence: `scripts/queue-monitor.ps1` repairs settled blocked tasks only by
  spawning `queue-repair`, which can commit on the task branch but cannot
  mutate the queue or rewrite history.
- Problem: two guard-block classes fixed by hand in the operator loop are
  unrecoverable by the monitor: a replay-induced `fixture-freeze-blocked`
  block whose recorded fixture/reviewer SHAs are stale, and a
  `reviewer-tree-violation` block whose branch tip is clean and descends from
  the recorded reviewer-start tip.
- Smallest proposed fix: for a settled blocked candidate, inspect the last
  guard-block progress event; verify the complete replay SHA map plus
  `check-fixture-freeze.ps1` for a replay-induced fixture freeze, or the clean
  branch tip and ancestor reviewer-start tip for a reviewer-tree violation,
  then call `queue-control.ps1 -MarkReady <id>` with the required detail and
  fall through to `queue-repair` on any refusal.
- Scope: `scripts/queue-monitor.ps1` (mechanical pre-repair path and
  self-tests), `docs/queue-lanes.md`, `docs/queue-progress.md`.
- PR: #1092
- Resolved (2026-12-29, task W33): the monitor now runs a mechanical
  pre-repair path before queue-repair for settled blocked candidates whose
  last guard-block event is a replay-induced `fixture-freeze-blocked` (complete
  subject mapping of every recorded SHA, plus a passing
  `check-fixture-freeze.ps1` check on the mapped fixture) or a
  `reviewer-tree-violation` (clean branch tip with the recorded reviewer-start
  tip as an ancestor). On success it calls `queue-control.ps1 -MarkReady` with
  the current tip and logs `mechanical: marked ready <id>` in the pass line and
  `logs/queue-monitor.log`; any refusal leaves the queue untouched and falls
  through to queue-repair with the cooldown and budget unchanged.
