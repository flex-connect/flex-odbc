---
id: DEF-2026-12-06-the-architect-and-planner-agent-files-do
kind: def
state: resolved
status_text: resolved (2026-12-11, main session)
title: The architect and planner agent files do not name the progress contract
date: 2026-12-06
track: tooling
order: 285
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: tooling
- Found by: architect, while implementing runner progress events
  (`5-runner-progress-events`)
- Observed: `.claude/agents/task-architect.md` describes the stage machine
  without a progress step, and `.claude/agents/queue-planner.md`'s sample task
  record has no `progress` field. The runner brief in
  `scripts/queue-runner.ps1` and `docs/queue-progress.md` carry the contract
  instead.
- Expected: the architect instructions should say to append a progress event
  after every stage transition and subagent spawn before waiting, refresh
  `claimed_at` in the same queue write, and never print progress to stdout;
  the planner's sample record should show the optional, backward-compatible
  `progress` array.
- Update (2026-12-11): the exact edits are the `task-architect` and
  `queue-planner` sections of `docs/agent-changes/agent-progress-contract.md`.
- Resolved (2026-12-11, main session): the checkpoint paragraph, the
  branch-from-`origin/main` text, and the lane-worktree rule are in
  `.claude/agents/task-architect.md`; the `progress` bullet and the sample
  `progress` array are in `.claude/agents/queue-planner.md`. No code change.
