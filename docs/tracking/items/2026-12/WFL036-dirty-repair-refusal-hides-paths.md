---
id: WFL036-dirty-repair-refusal-hides-paths
kind: issue
state: resolved
status_text: resolved (2026-12-29, task W36, PR #1103)
title: queue-monitor dirty repair refusal hides the dirty paths and deletes the repair worktree
date: 2026-12-29
track: workflow
priority: medium
effort: M
rationale: a repair worktree reported dirty after a clean post-commit status was refused with a bare message and the finally block removed the worktree and temp branch, so the dirty paths and repair commit were lost, and the tracked `.claude/agents/queue-repair.md` was deleted by the monitor's own agent-brief cleanup.
evidence: `scripts/queue-monitor.ps1`, `docs/queue-lanes.md`, `docs/queue-progress.md`
action: name the worktree path, short repair commit, kept branch, and dirty paths in the refusal text and `logs/queue-repair.log`, keep the repair worktree and temp branch on a dirty refusal, and copy the agent brief only when the worktree lacks it and remove only the monitor's own copy.
source: operator note (2026-12-29)
updated: 2026-12-31
---

- Evidence: `scripts/queue-monitor.ps1` `Invoke-MonitorRepair` copied
  `.claude/agents/queue-repair.md` over the worktree file and removed it in the
  inner `finally`, deleting a tracked brief and leaving ` D
  .claude/agents/queue-repair.md`; the dirty check then refused with the bare
  text `repair left uncommitted changes` and the outer `finally` removed the
  worktree and temp branch.
- Problem: the refusal did not say which paths were dirty or which commit the
  repair made, and the cleanup destroyed the evidence and the repair commit.
- Smallest proposed fix: include the worktree path, short commit, kept branch,
  and dirty paths in the refusal text and `logs/queue-repair.log`, skip
  `Remove-MonitorRepairWorktree` on a dirty refusal, and copy/remove the agent
  brief only when the monitor created it.
- Scope: `scripts/queue-monitor.ps1` (repair and self-tests),
  `docs/queue-lanes.md`, `docs/queue-progress.md`.
- Status: resolved (2026-12-29, task W36).
- PR: #1103
- Resolved (2026-12-29, task W36): `Invoke-MonitorRepair` now copies
  `.claude/agents/queue-repair.md` only when the repair worktree lacks it and
  removes only its own copy, so a tracked brief is never deleted. A dirty
  worktree is refused with `repair left uncommitted changes at <worktree path>
  (commit <short>; kept worktree and branch <branch>): <dirty paths>`, logged
  to `logs/queue-repair.log` and the pass line, and the repair worktree and
  temp branch are kept for inspection. The monitor does not move the task
  branch: on the temp-branch path the task branch tip is unchanged, while on
  the `OnTaskBranch` path (the worktree was created directly on the task
  branch) the kept worktree holds the repair commit on the task branch;
  `-Unblock` is not called, and the attempt still counts. A clean repair still
  fast-forwards (or moves) the task branch, unblocks, and removes the worktree
  and temp branch.
