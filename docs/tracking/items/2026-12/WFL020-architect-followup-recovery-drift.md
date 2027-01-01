---
id: WFL020-architect-followup-recovery-drift
kind: issue
state: resolved
status_text: resolved (2026-12-31, task W20, PR #1177)
title: `task-architect.md` follow-up says recovery; code routes to the architect repair brief
date: 2026-12-27
track: workflow
priority: low
effort: L
rationale: `task-architect.md` follow-up says recovery; code routes to the architect repair brief
evidence: `.claude/agents/task-architect.md`
action: reword `task-architect.md:164-168` to say the runner routes to the architect repair brief (one per distinct fingerprint, cap 3). Operator-applied (`.claude/`).
source: docs/workflow/agreed-findings.md
plan: PT-06, PT-20
updated: 2026-12-31
---

- Evidence: `.claude/agents/task-architect.md:164-168` ("The runner blocks the
  task and starts you again in recovery"); `scripts/queue-runner/delivery.ps1:2288-2307`
  calls `Invoke-ArchitectRepairRoute` (`scripts/queue-runner/triage.ps1:512-543`:
  `pending` at `implemented`, `architect-repair` event);
  `Build-ArchitectRepairBrief` at `scripts/queue-runner/briefs.ps1:5-66` is the
  "architect repair" mode, not `Build-ArchitectRecoveryBrief:239-378`.
- Problem: the agent file describes the wrong mode; the architect may expect
  the recovery brief.
- Smallest fix: reword `task-architect.md:164-168` to say the runner routes to
  the architect repair brief (one per distinct fingerprint, cap 3).
  Operator-applied (`.claude/`).
- Scope: one operator-applied `.claude/` edit (or a `docs/agent-changes`
  record).
- Status: open (new, W20).
- PR: #1177
- Resolved (2026-12-31, task W20):
  `docs/agent-changes/task-architect-repair-brief.md` carries the exact
  operator-applied wording for `.claude/agents/task-architect.md:177-181`
  (the runner routes to the architect repair brief, one per distinct failure
  fingerprint, cap 3); no behavior change.
