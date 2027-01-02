---
id: WFL117-coder-tester-reviewer-mailbox
kind: issue
state: resolved
status_text: resolved (2027-01-02, per-task mailbox folder, message format, runner claim/done lifecycle, briefs, docs, and selftests, PR #1236)
title: coder, tester, and reviewer exchange messages through the architect's context; use a file-based per-task mailbox instead
date: 2027-01-01
track: workflow
priority: low
effort: M
rationale: tester-coder and coder-reviewer messages are pasted through the architect, whose long-lived context is resent every turn and used ~69% of prompt tokens on Dec 28-31.
evidence: `docs/developer/ai-assisted-development.md:416-421`, `.claude/agents/task-architect.md:152-155`, `.claude/agents/task-coder.md:28-33`, `.claude/agents/task-tester.md:30-34`, `.claude/agents/task-reviewer.md:68-70`, `scripts/queue-runner/briefs.ps1:83-84`, `docs/developer/agent-briefs.md:26`, `docs/developer/agent-briefs.md:51-53`, `docs/archive/agent-changes/token-opt-followup.md:126-137`
action: define a per-task mailbox folder and message file format; update the architect, coder, tester, and reviewer agent docs and briefs; have the runner create and clean the folder; measure architect prompt tokens per task before and after from usage-model logs.
summary: define a per-task mailbox folder and structured message files so tester-coder and coder-reviewer exchanges are not pasted through the architect; keep the architect checkpoint, fixture-revision rules, and 3-round limit; the reviewer tags each finding with severity, size, and file:line and never applies fixes; the architect decides who fixes each finding and records that in the mailbox; measure architect prompt tokens before and after.
source: operator note (2027-01-01)
updated: 2027-01-02
---

- Function: workflow
- Found by: operator, after the WFL104 token-opt usage analysis (question 9)
- Observed: in the queue workflow, tester↔coder (spec-defect revision loop,
  `docs/developer/ai-assisted-development.md:416-421`) and coder↔reviewer
  (findings and fixes) messages are relayed by `task-architect`. Claude Code
  subagents cannot message each other directly, so each exchange is pasted
  through the architect's context. On 2027-01-01, the WFL104 analysis found
  the main agent (architect) uses ~69% of prompt tokens (Dec 28-31), mostly
  because its long-lived, growing context is resent on every turn.
- Expected: subagents write messages to a per-task mailbox folder (for
  example `.local/queue/tasks/<id>/msgs/`, or inside the planned per-task
  state folder) as small structured files (`from`, `to`, `type`:
  `spec-defect` | `revision` | `finding` | `fix`, refs to `file:line` and
  commit). The architect passes only file paths and decisions, not full
  text. The reviewer tags each finding in its mailbox message with
  severity, fix size (for example `size: trivial | small | normal`), and
  `file:line`. The reviewer never applies fixes itself, so review stays
  independent. The architect decides who fixes each finding. The architect
  fixes a finding itself only when all of these hold: severity Low, a
  one- or two-line change, no behavior change (typos, names, comments, doc
  wording), and no touch to frozen fixture paths, `unsafe`, FFI, or wire
  code. Everything else goes to the coder, with the message file path. The
  architect records who fixed what in the mailbox (for example "fixed by
  architect in <sha>" or "sent to coder"). A frozen-file change still
  needs the tester route and a `Fixture-Revision` trailer. The architect
  keeps its checkpoint role: fixture revisions still need tester
  ownership, a new fixture commit, the `fixture-committed` checkpoint, and
  a `Fixture-Revision` trailer. The 3-round limit stays.
- Needed: define the message file format and folder, including a `size`
  field on finding messages; update the `task-architect`, `task-coder`,
  `task-tester`, and `task-reviewer` agent docs and the briefs; add the
  reviewer-fix ownership rule to `.claude/agents/task-architect.md` and
  `.claude/agents/task-reviewer.md` (and the briefs if they describe
  finding handling); have the runner create and clean the folder; measure
  the architect's prompt tokens per task before and after, using
  `usage-model` logs.
- Note: this builds on PR #1072's batch fix of Low-only findings without
  re-review.
- Non-goal: true peer-to-peer messaging (the Claude Code experimental agent
  teams mode), because it would bypass the architect checkpoint.
- PR: #1236
- Resolved (2027-01-02): defined the per-task mailbox
  `.local/queue/tasks/<id>/msgs/` and the structured message format (`from`,
  `to`, `type`: `spec-defect` | `revision` | `finding` | `fix`, `refs`
  `file:line` and `commit:<sha>`, `severity` and `size`: `trivial` | `small` |
  `normal` on findings) in `docs/developer/ai-assisted-development.md` §5.1
  and `docs/developer/agent-briefs.md`. Added `Get-TaskMailboxDirectory`,
  `Initialize-TaskMailbox`, and `Clear-TaskMailbox` to
  `scripts/queue-runner/queue-store.ps1`; the runner creates the folder at
  claim (`scripts/queue-runner.ps1`) and removes it at done
  (`scripts/queue-runner/delivery.ps1`). Added the mailbox instructions and
  the reviewer-fix ownership rule to `Build-ArchitectBrief`,
  `Build-ArchitectRepairBrief`, `Build-ArchitectRecoveryBrief`, and
  `Build-ArchitectConflictRepairBrief` in `scripts/queue-runner/briefs.ps1` and to
  the Tester, Coder, and Reviewer brief templates. Added selftests
  `mailbox-folder`, `mailbox-brief`, and `mailbox-docs` in
  `scripts/queue-runner/selftest.ps1`; the D3 gate is green. The selftests
  cover the mailbox helpers directly; the claim and done call sites
  (`Initialize-TaskMailbox` in `scripts/queue-runner.ps1` and
  `Clear-TaskMailbox` in `scripts/queue-runner/delivery.ps1`) are not
  hermetically tested, and that gap is noted in `selftest.ps1`.
- Measurement (2027-01-02): before, from the WFL104 usage-model analysis for
  Dec 28-31, the main agent (architect) used 69.1% of prompt tokens (1,064M
  usage-total vs 3,298M usage-model prompt tokens). After: not yet measurable
  because no task has run under the mailbox workflow; measure architect prompt
  tokens per task from `usage-model` logs after the first tasks run under it.
- Follow-up: take the after measurement from `usage-model` logs after the
  first tasks run under the mailbox workflow and compare the architect
  prompt-token share against the 69.1% baseline (Dec 28-31, 1,064M of
  3,298M).
- Operator follow-up: apply the intended agent-doc text under
  `.claude/agents/` recorded in the task notes, and allow `task-reviewer`
  mailbox writes in `.claude/hooks/block-reviewer-writes.mjs` (it currently
  denies all `Write`/`Edit` and file-writing cmdlets for `task-reviewer`; the
  lane cannot touch `.claude/`).
