---
id: WFL009-apply-record-stale-anchors
kind: issue
state: resolved
status_text: resolved (2026-12-30, task W9, PR #1162)
title: the pending `.claude/` apply-record's "before" anchors are stale
date: 2026-12-27
track: workflow
priority: low
effort: M
rationale: the pending `.claude/` apply-record's "before" anchors are stale
evidence: `docs/agent-changes/queue-checkpoint-command.md`
action: refresh the "before" blocks and line anchors in the record when the operator applies it.
source: docs/workflow/agreed-findings.md
plan: PT-20
updated: 2026-12-31
---

- Evidence: `docs/agent-changes/queue-checkpoint-command.md:96-109` (§2b) gives
  a "before" block for `.claude/agents/task-architect.md:70-71`, but that range
  now holds the `reviewed` bullet; the `blocked` text is at `:82-85`. The record
  is stale in three more places: the inline `:58-67` reference (reviewed is
  `:70-79`); §1's `task-coder.md:33-36` "before" block, which now sits at
  `:38-45`; and §2's `task-architect.md:17-28` "before" block, which is already
  applied (the tree now uses `queue-control.ps1`).
- Problem: applying the record verbatim will fail to match and leave the host
  text unretargeted.
- Smallest fix: refresh the "before" blocks and line anchors in the record when
  the operator applies it.
- Scope: one docs-only PR (`docs/agent-changes/queue-checkpoint-command.md`).
- Status: fixed (2026-12-30, task W9): the record is marked applied 2026-12-24
  (PR #966, `f0b016e1`); §1, §2b, §3, and §4/§4b are marked already applied
  with refreshed anchors and current-tree text; `queue-proposer-agent.md` is
  marked applied.
- Queued as: task W9 (branch `feat/w9-agent-changes-anchors-refresh`, lane 2).
- PR: #1162
- Resolved (2026-12-30, task W9): `docs/agent-changes/queue-checkpoint-command.md`
  marks all sections applied with current anchors (`task-coder.md:40-43`,
  `task-architect.md:24-36` and `:91-95`, `queue.md:5-14` and `:18-33`,
  `document-audit/SKILL.md:151-154` and `:155-156`);
  `docs/agent-changes/queue-proposer-agent.md` is marked applied 2026-12-24.
  No code change.
