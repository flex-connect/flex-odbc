---
id: DEF-2026-12-10-reviewer-and-architect-agent-files-still
kind: def
state: resolved
status_text: resolved (2026-12-11, main session)
title: Reviewer and architect agent files still require a duplicate full gate
date: 2026-12-10
track: tooling
order: 169
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: tooling
- Found by: architect, while implementing the delivery overlap and the
  review-gate policy (`7-dev-flow-timing`)
- Observed: `.claude/agents/task-reviewer.md` tells the reviewer to run the D3
  gate once unconditionally, and `.claude/agents/task-architect.md` does not
  describe the runner's early PR submission at `implemented`. The new policy
  (D3, the orchestration protocol, and the runner-installed architect brief)
  says the reviewer skips the full gate when the coder's green gate covers the
  same tree and review changes nothing, and that any review fix re-runs it.
- Expected: the reviewer file carries the skip condition and the fix rule; the
  architect file names the early `pr-submitted` event, the unchanged stage,
  and the merge gate on `reviewed`.
- Update (2026-12-11): the exact agent-file edits are in
  `docs/agent-changes/reviewer-duplicate-gate.md`. `scripts/queue-runner.ps1`
  (`Test-EarlyPrSubmit`/`Invoke-EarlyPrSubmit`, and the delivery gate on
  `reviewed`) and `docs/roadmap.md` (D3, the orchestration protocol, and the
  reviewer brief) already carry the contract and need no change.
- Resolved (2026-12-11, main session): the reviewer skip condition and the
  re-run rule are in `.claude/agents/task-reviewer.md`; the early
  `pr-submitted` event, the unchanged stage, and the merge gate on `reviewed`
  are in `.claude/agents/task-architect.md`. No driver or wire change.
