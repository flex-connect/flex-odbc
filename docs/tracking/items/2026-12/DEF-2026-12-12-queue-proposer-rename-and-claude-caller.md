---
id: DEF-2026-12-12-queue-proposer-rename-and-claude-caller
kind: def
state: resolved
status_text: resolved (2026-12-24, interactive apply)
title: Queue proposer rename and `.claude/` caller updates wait for the main session
date: 2026-12-12
track: tooling
order: 123
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: tooling
- Found by: architect, while implementing `7-queue-control-split`
- Observed: the queue scripts now split four jobs — `queue-proposer.ps1`
  proposes and never writes the live queue, `queue-control.ps1` performs every
  mutation and checkpoint, `queue-runner.ps1` runs and reports, and the feeder
  paces. The `.claude/` agent briefs still name the old per-function surface:
  `queue-planner.md`, `queue-runner.ps1 -Checkpoint`, `-AddTask`, and
  `-Unblock`.
- Expected: `.claude/agents/queue-proposer.md` replaces
  `.claude/agents/queue-planner.md`, and every coder, architect, `/queue`, and
  document-audit command names `scripts/queue-control.ps1` for mutations and
  checkpoints and `scripts/queue-proposer.ps1` plus `-ApplyProposal` for
  planning.
- Needed: a main-session change applying the two exact proposals in the same
  commit: `docs/agent-changes/queue-proposer-agent.md` (create the proposer
  brief, delete the planner file) and
  `docs/agent-changes/queue-checkpoint-command.md` (the four caller edits;
  rechecked against `origin/main` on 2026-12-12 by task
  `7-agent-queue-command-proposal`, which superseded the
  `queue-control-callers.md` stub). Apply after this PR merges and both lanes
  are quiet; the feeder task `7-queue-feeder` depends on the rename. No driver,
  wire, or queue-format change.
- Resolved (2026-12-24, interactive apply): `.claude/agents/queue-proposer.md`
  replaces `.claude/agents/queue-planner.md`, and the task-coder,
  task-architect, `/queue`, and document-audit callers now name
  `scripts/queue-control.ps1` for mutations and checkpoints and
  `scripts/queue-proposer.ps1` plus `-ApplyProposal` for planning.
