---
id: DEF-2026-12-06-claude-agents-task-coder-md-does-not-nam
kind: def
state: resolved
status_text: resolved (2026-12-11, main session)
title: `.claude/agents/task-coder.md` does not name the coder sub-stage checkpoints
date: 2026-12-06
track: tooling
order: 284
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: tooling
- Found by: coder, while adding coder sub-stage progress events
  (`5-runner-coder-stages`)
- Observed: `.claude/agents/task-coder.md` does not mention the `progress`
  array or the runner checkpoint. The roadmap coder brief and
  `docs/queue-progress.md` carry the instruction instead.
- Expected: the coder agent file should tell task-coder to checkpoint
  `sdk-implemented`, `mock-implemented`, `sample-rust`, `sample-csharp`,
  `sample-java`, `gate-start`, and `gate-done` through
  `.\scripts\queue-runner.ps1 -Checkpoint <task-id> -Event <slug> -QueuePath
  <absolute path>`, with the host-local and wide skip rules, and must not print
  progress to stdout.
- Update (2026-12-11): the exact edit is the coder section of
  `docs/agent-changes/agent-progress-contract.md`.
- Resolved (2026-12-11, main session): the coder bullet is applied to
  `.claude/agents/task-coder.md`. No code change.
