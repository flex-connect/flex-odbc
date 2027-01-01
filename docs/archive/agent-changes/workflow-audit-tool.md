# Implementation brief: workflow audit tool

- Status: applied 2026-12-20 (`9b036713`); the `workflow-audit` skill, the
  `workflow-cartographer`/`workflow-evaluator` agents, and `scripts/audit.ps1`
  are present.

## Goal

Add an on-demand **workflow audit** modeled on the existing architecture
audit. It must answer two questions with evidence:

1. Does the queue workflow's code match the human-facing workflow docs —
   `docs/ai-assisted-development.md`, `docs/queue-lanes.md`,
   `docs/queue-progress.md`, `CLAUDE.md`, and the agent definitions?
2. Does every documented rule, boundary, and invariant have an implementation
   and a self-test, and is every code behavior documented?

The audit is read-only for source. It produces a cumulative findings ledger
for the operator; it never fixes, commits, or pushes.

## Read first

- `.claude/skills/architecture-audit/SKILL.md` — the pattern to mirror.
- `.claude/agents/architecture-cartographer.md` and
  `.claude/agents/architecture-evaluator.md` — the agent pattern.
- `scripts/audit.ps1` and `scripts/check-audit-deliverable.ps1` — the wrapper
  and cumulative-ledger guard.
- `docs/ai-assisted-development.md` — roles, boundaries (§4.1), invariants
  (§10), failure handling, and the log format.
- `docs/queue-lanes.md`, `docs/queue-progress.md`, `CLAUDE.md`,
  `.claude/commands/queue.md`.
- `.claude/agents/task-*.md` — the role contracts.
- `scripts/queue-runner.ps1`, `scripts/queue-control.ps1`,
  `scripts/queue-proposer.ps1`, and their `-SelfTest*` suites.

## Files to create

- `.claude/skills/workflow-audit/SKILL.md`
- `.claude/agents/workflow-cartographer.md`
- `.claude/agents/workflow-evaluator.md`
- `docs/workflow/agreed-findings.md` — tracked, cumulative, `W` finding IDs.
- `docs/workflow/workflow-map.md` — git-ignored snapshot written by the
  cartographer.
- `docs/workflow/workflow-review.md` — git-ignored snapshot written by the
  evaluator.
- `.claude/commands/workflow-audit.md` — optional convenience command that
  invokes the skill.

## Files to modify

- `scripts/audit.ps1`: add `workflow` to `-Kind`; deliverable
  `docs/workflow/agreed-findings.md`; prefix `W`; skill `workflow-audit`.
- `scripts/check-audit-deliverable.ps1`: accept prefix `W` (and `S` if the
  security brief lands in the same change) and extend `-SelfTest`.
- `.gitignore`: ignore `docs/workflow/workflow-map.md` and
  `docs/workflow/workflow-review.md`.
- `docs/ai-assisted-development.md`: add the audit roles to the role table and
  the source-of-truth map, and link the workflow ledger.
- `README.md`: add the workflow audit to the documentation list.

## Agent definitions

`workflow-cartographer` (model: sonnet; tools: Read, Glob, Grep, PowerShell,
Write; writes only `docs/workflow/workflow-map.md`):

- Inventory the documented workflow: roles and boundaries, task lifecycle,
  stage ladder, triage actions and budgets, failure fingerprints and the
  identical-delivery guard, combined replay, `.claude/` guard, iteration
  limits, architect-block, status colors, log format, task-id slugs, queue
  locking, and the validation checklist.
- Map each documented statement to the implementing function(s) and the
  self-test(s), with exact `file:line` citations. Example mappings:
  - triage `fix`/`repair`/`retry` → `Invoke-TriageVerdict`,
    `Invoke-TriageFixVerdict`, `Get-TriageFixRefusal`,
    `Get-ArchitectRepairRefusal` → `-SelfTestTriage`, `-SelfTestTooling`;
  - fingerprints and identical guard → `Get-CiFailureFingerprint`,
    `Get-IdenticalDeliveryBlock` → `-SelfTestTooling`;
  - combined replay (`task-architect` starts `task-coder` delivery repair) →
    `Invoke-ArchitectConflictRepair`, `Build-ArchitectConflictRepairBrief`,
    `Get-CombinedReplayFixRefusal` → `-SelfTestRepair`, `-SelfTestTooling`;
  - PR follow-up (`task-architect` starts `task-pr-watcher`) →
    `Invoke-ArchitectPrFollowUp`, `Build-ArchitectPrFollowUpBrief`,
    `ConvertFrom-PrFollowUpVerdict` → `-SelfTestTriage`;
  - `.claude/` guard → `Get-SensitiveDeliverableReason`, pre-claim guard →
    `-SelfTestTooling`, `queue-control -SelfTest`;
  - iteration limits and architect block → agent files, runner brief,
    `Get-ArchitectBlockReason` → `-SelfTestTooling`;
  - status colors and log format → `Get-TaskDisplayState`,
    `Format-LogLine`, `Get-EventLogFields` → `-SelfTestTooling`;
  - task-id slugs and log paths → `Add-QueueTaskRecord`,
    `Get-SafeTaskLogId` → `-SelfTestTooling`, `queue-control -SelfTest`.
- Also inventory code-only guards and behaviors that have no obvious doc
  section, and doc statements with no code/test.
- Report gaps and open questions. Do not judge and do not edit code.

`workflow-evaluator` (model: opus; tools: Read, Glob, Grep, PowerShell;
writes only `docs/workflow/workflow-review.md`):

- Find drift in both directions: a documented invariant with no
  implementation/test; an implementation guard with no documentation; a role
  boundary in an agent file that differs from the runner brief or the table; a
  stale waterfall or "read-only triage" statement; a status/log mapping that
  does not match the docs.
- Verify each documented invariant from
  `docs/ai-assisted-development.md` §10 against the code and its self-test.
- Verify role boundaries from §4.1 against `.claude/agents/task-*.md` and the
  runner briefs.
- Verify the log format and status colors in
  `docs/queue-progress.md`/`docs/queue-lanes.md` against
  `Format-LogLine`/`Get-EventLogFields`/`Get-TaskDisplayState`.
- Verify the triage action table, budgets, and refusal conditions against
  `Invoke-TriageVerdict`/`Get-ArchitectRepairRefusal`/`Get-TriageFixRefusal`.
- Re-verify every prior finding in `docs/workflow/agreed-findings.md` and
  report its status in a "Prior findings" section; never drop or renumber IDs.
- Cite exact `file:line`. High/medium disputes go to the human as
  **Disputed — human decision required**.

## Skill stages

Mirror `architecture-audit`:

1. **Cartographer** — spawn `workflow-cartographer` with the base commit and
   the doc/code inventory. It writes only the map.
2. **Evaluator** — spawn `workflow-evaluator` with the map and the prior
   ledger. It writes only the review.
3. **Reconciliation** — the architect/human session writes
   `docs/workflow/agreed-findings.md`:
   - header: date, base commit, inputs, counts;
   - Accepted table and one section per finding (`W` ID, severity, evidence,
     problem, smallest fix, scope);
   - Disputed — human decision required;
   - Withdrawn (low, with new evidence), Rejected (non-actionable), Accepted
     by design;
   - Suggested order.
   - At most two counter-rounds; high/medium disputes always go to the human.
   - No source changes; each accepted finding maps to one reviewable PR.

The ledger is cumulative: read the committed ledger first, re-verify every
prior `W` ID, carry forward unresolved findings with refreshed evidence, add
new IDs, and never renumber/reuse/delete. Run
`.\scripts\check-audit-deliverable.ps1 -Prefix W -Deliverable docs/workflow/agreed-findings.md`
after writing. The agent must not commit or push; when run through
`scripts/audit.ps1 -Kind workflow`, the wrapper snapshots, guards, and commits
the ledger after a pass.

## Guardrails

- Agents never edit source, tests, specs, baselines, configuration, or policy.
- High/medium findings cannot be withdrawn or rejected by an agent.
- `.claude/` writes are guarded in queue tasks: create the skill and agent
  files interactively, not from a queue lane.
- The audit never changes code or queue state. It produces the ledger and a
  report.

## Verification

- `.\scripts\check-audit-deliverable.ps1 -Prefix W -SelfTest` passes.
- `.\scripts\audit.ps1 -Kind workflow -WhatIf` prints the brief and changes
  nothing.
- `.\scripts\queue-runner.ps1 -SelfTestTooling`, `-SelfTestTriage`,
  `-SelfTestRepair`, `-SelfTestCheckWait`, `-SelfTestLaneWorktree`,
  `-SelfTestGracefulStop`, and `.\scripts\queue-control.ps1 -SelfTest` pass.
- `.\scripts\gate.ps1 -Base origin/main` passes.
- Run the skill on a clean tree; confirm the ledger preserves every prior `W`
  ID and that the evaluator reports both directions of drift.

## Acceptance

- The skill, both agents, the ledger paths, and the wrapper kind exist.
- A fresh run produces `docs/workflow/agreed-findings.md` with `W` IDs and a
  complete doc-to-code and code-to-doc review.
- Every invariant in §10 maps to code and a self-test, or is recorded as a
  finding.
- No source, test, spec, baseline, config, or queue-state change is made by
  the audit.
