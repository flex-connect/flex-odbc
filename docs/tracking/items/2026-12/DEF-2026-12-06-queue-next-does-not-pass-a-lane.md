---
id: DEF-2026-12-06-queue-next-does-not-pass-a-lane
kind: def
state: resolved
status_text: resolved (2026-12-11, main session)
title: `/queue next` does not pass a lane
date: 2026-12-06
track: tooling
order: 287
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: tooling
- Found by: reviewer, while adding two-lane queue runs (`5-runner-queue-lanes`)
- Observed: `.claude/commands/queue.md:17` runs `.\scripts\queue-runner.ps1
  -Once` and `:27` describes starting the runner without a lane. A run now
  requires `-QueueNumber 1|2` (`scripts/queue-runner.ps1` line 770), so both
  invocations fail with the "required to run a lane" error.
- Expected: the command file's `next` and unattended-loop lines pass a lane
  (`-QueueNumber 1` or `2`), or document `/queue next <lane>`; `init`, `status`,
  and `unblock` stay lane-free.
- Update (2026-12-11): the exact edit is the `.claude/commands/queue.md`
  section of `docs/agent-changes/agent-progress-contract.md`.
- Resolved (2026-12-11, main session): `/queue next <lane>` and the
  unattended-loop command now pass `-QueueNumber` and the absolute queue path;
  `init`, `status`, and `unblock` stay lane-free. No code change.
