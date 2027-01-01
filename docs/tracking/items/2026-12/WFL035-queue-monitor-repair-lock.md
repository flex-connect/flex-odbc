---
id: WFL035-queue-monitor-repair-lock
kind: issue
state: resolved
status_text: resolved (2026-12-29, task W35, PR #1094)
title: queue-monitor has no cross-process repair lock
date: 2026-12-29
track: workflow
priority: medium
effort: M
rationale: the watch loop and a separate -Once pass can both pick the same settled blocked task and race on its repair worktree and unblock call, and the repair state is per-process.
evidence: `scripts/queue-monitor.ps1`, `scripts/queue-control.ps1`, `docs/queue-lanes.md`, `docs/queue-progress.md`
action: add a per-task cross-process repair lock beside the queue, acquired before the mechanical pre-repair path and the queue-repair decision/attempt, held across worktree creation, the queue-repair agent run, the branch update, and the queue-control call, released in finally, skipping and logging on a live owner and reclaiming a dead owner's stale lock.
source: operator note (2026-12-29)
updated: 2026-12-31
---

- Evidence: `scripts/queue-monitor.ps1` `Invoke-MonitorPass` reads the queue
  without a lock and calls `Get-MonitorRepairCandidates`, `Invoke-MonitorRepair`,
  and `New-MonitorRepairWorktree`; `$script:MonitorRepairState` is per-process
  and `New-MonitorRepairWorktree` only checks `Test-Path` before
  `git worktree add`.
- Problem: `Invoke-MonitorMain` and a separate `-Once` pass can both read the
  queue, pick the same settled blocked task, and call `Invoke-MonitorRepair`;
  two processes can race on `.worktrees/queue-repair-<id>`, one can unblock a
  task while the other is still repairing it, and a dead owner leaves no
  cross-process guard.
- Smallest proposed fix: take a per-task lock file beside the queue
  (`<QueuePath>.repair-<safe-id>.lock`, JSON `{ pid, token, started_at }`)
  before the mechanical pre-repair path and before the queue-repair
  decision/attempt, hold it across worktree creation, the `queue-repair` agent
  run, the task branch update, and the `queue-control.ps1 -MarkReady`/`-Unblock`
  call, release it in `finally`, skip and log a candidate whose lock is held by
  another live pid, and reclaim a lock whose owner pid is dead.
- Scope: `scripts/queue-monitor.ps1` (repair lock and self-tests),
  `docs/queue-lanes.md`, `docs/queue-progress.md`.
- Status: resolved (2026-12-29, task W35).
- PR: #1094
- Resolved (2026-12-29, task W35): the monitor now acquires a per-task
  cross-process repair lock before handling a candidate, re-reads the queue
  under the lock to confirm the candidate is still blocked and settled with the
  same fingerprint, holds the lock across the mechanical pre-repair path,
  worktree creation, the `queue-repair` agent run, the branch update, and the
  `-MarkReady`/`-Unblock` call, and releases it in `finally` on success,
  failure, skip, and dry-run paths. A live owner's lock causes the candidate to
  be skipped and logged as `lane <n>: repair skipped <id> (repair lock held by
  pid <pid>)` in the pass line and `logs/queue-monitor.log`; a dead owner's
  lock, or a lock whose `started_at` is older than the repair timeout plus five
  minutes (a reused pid), is reclaimed under an exclusive open that verifies
  the stale pid/started_at before deleting it. An unreadable or empty lock is
  treated as held until it ages past that threshold. The repair
  cooldown/budget and the mechanical pre-repair path are unchanged.
