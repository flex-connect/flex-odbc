# task-architect repair-brief wording — applyable proposal

- Target: `.claude/agents/task-architect.md:177-181`
- Status: open (operator-applied).
- Finding: W20 in `docs/workflow/agreed-findings.md`.
- Contract: `scripts/queue-runner/delivery.ps1:2822-2842` routes a PR
  follow-up `repair` through `Invoke-ArchitectRepairRoute`
  (`scripts/queue-runner/triage.ps1:554-585`); `Get-ArchitectRepairRefusal`
  (`scripts/queue-runner/triage.ps1:474-547`) refuses a repeated failure
  fingerprint and caps repairs at `$script:ArchitectRepairLimit = 3`
  (`scripts/queue-runner.ps1:371`); `Get-ArchitectBriefKind`
  (`scripts/queue-runner/triage.ps1:465-468`) selects
  `Build-ArchitectRepairBrief` (`scripts/queue-runner/briefs.ps1:5-62`), not
  `Build-ArchitectRecoveryBrief` (`scripts/queue-runner/briefs.ps1:369-396`).
- Why: the agent definition says the runner starts the architect again in
  recovery; the code routes to the architect repair brief, a delivery repair
  that allows `task-tester`, `task-coder`, and `task-reviewer` (not
  `task-triage`).

## `.claude/agents/task-architect.md:177-181` — before (verbatim)

```markdown
- failed or conflicting: report `repair` with the failing check or conflicting
  paths as evidence. The runner blocks the task and starts you again in
  recovery, where you can spawn `task-coder` or `task-triage`; the runner gates
  and pushes. Report `blocked` with evidence when the failure is substantive or
  the bounded repairs are exhausted.
```

## `.claude/agents/task-architect.md:177-181` — after

```markdown
- failed or conflicting: report `repair` with the failing check or conflicting
  paths as evidence. The runner routes the task to the architect repair brief
  (one per distinct failure fingerprint, cap 3), where you can fix it yourself
  or spawn `task-coder`, `task-tester`, or `task-reviewer`; the runner gates
  and pushes. Report `blocked` with evidence when the failure is substantive or
  the bounded repairs are exhausted.
```

## Verification

- `.claude/agents/task-architect.md:177-181` is the `failed or conflicting`
  bullet under **Delivery follow-up**; only that bullet changes.
- `scripts/queue-runner/delivery.ps1:2829` calls `Invoke-ArchitectRepairRoute`
  for a PR follow-up `repair`; `scripts/queue-runner/triage.ps1:543-545`
  refuses a fingerprint already repaired, and `triage.ps1:479-480` refuses
  once `$script:ArchitectRepairLimit` (3) repairs are spent.
- `scripts/queue-runner/briefs.ps1:5-62` is the repair brief; its spawn list
  is `task-tester`, `task-coder`, and `task-reviewer` (lines 15-16, 38-41).
- The heading at `.claude/agents/task-architect.md:151-154` ("two extra
  modes") is unchanged; the repair brief is a delivery repair, not the
  blocked-task recovery brief.
