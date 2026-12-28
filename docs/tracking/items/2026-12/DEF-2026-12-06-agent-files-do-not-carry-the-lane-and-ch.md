---
id: DEF-2026-12-06-agent-files-do-not-carry-the-lane-and-ch
kind: def
state: resolved
status_text: resolved (2026-12-11, main session)
title: Agent files do not carry the lane and checkpoint rules
date: 2026-12-06
track: tooling
order: 286
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: tooling
- Found by: coder, while adding two-lane queue runs (`5-runner-queue-lanes`)
- Observed: `.claude/agents/queue-planner.md` has no lane policy, and its
  front-matter description still names `.claude/queue/tasks.json` even though
  the queue is `target/queue/tasks.json`. `.claude/agents/task-architect.md`
  still creates the branch with `git checkout main` / `git pull` and checkpoints
  the queue by hand instead of through the locked command. The run-mode briefs
  in `scripts/queue-runner.ps1` and the planner brief in
  `scripts/queue-planner.ps1` carry the lane number, the
  branch-from-`origin/main` rule, and the `-Checkpoint` command until the agent
  files can be edited; `docs/queue-lanes.md` is the contract.
- Resolved (2026-12-10, `fix/queue-planner-lane-assignment`): the planner file
  now carries the queue path, the `queue` and `touches` fields, and the lane
  rule (dependency and disjoint `touches`, with the phase split only as a
  tie-breaker).
- Expected: the architect fetches `origin`, creates the branch with
  `git checkout -b <branch> origin/main`, never checks out local `main`, and
  writes every checkpoint with
  `.\scripts\queue-runner.ps1 -Checkpoint <task-id> -QueuePath <absolute path>`.
- Update (2026-12-11): the planner half is already applied; the remaining
  architect lane/checkpoint edits are in the `task-architect` section of
  `docs/agent-changes/agent-progress-contract.md`.
- Resolved (2026-12-11, main session): the architect file now fetches
  `origin`, creates the branch from `origin/main`, never checks out local
  `main`, and checkpoints only through the locked `-Checkpoint` command. No
  code change.
