# Workflow audit — agreed findings

Cumulative ledger of workflow-audit findings (`W` IDs). The audit compares the
human-facing workflow documents (`docs/ai-assisted-development.md`,
`docs/queue-lanes.md`, `docs/queue-progress.md`, `CLAUDE.md`, and the agent
definitions) with the queue code and its self-tests in both directions. The
code and its self-tests are the authority; a mismatch is a finding here, not a
licence to edit either side during the audit.

The audit is read-only for source, tests, specs, baselines, configuration, and
queue state. Each accepted finding maps to one reviewable PR through the normal
roles, opened by the operator.

## Run header

- Date: first run pending
- Base commit: first run pending
- Inputs: first run pending (`docs/workflow/workflow-map.md`,
  `docs/workflow/workflow-review.md`)
- Counts: 0 accepted, 0 rejected, 0 disputed, 0 withdrawn

**The first audit run is pending.** This file is seeded with the cumulative
structure only. No finding has been recorded yet, and none is implied by this
seed. Run the `workflow-audit` skill (or `.\scripts\audit.ps1 -Kind workflow`)
to produce the first map, review, and findings.

## Accepted

| ID | Sev | Category | One line | Owning area |
|---|---|---|---|---|
| _(none yet)_ | | | | |

## Findings

_(none yet — one section per accepted finding is added here: `W` ID, severity,
evidence at exact file:line, problem, smallest fix, scope.)_

## Disputed — human decision required

_(none yet)_

## Withdrawn (low, with evidence)

_(none yet)_

## Rejected (non-actionable)

_(none yet)_

## Accepted by design (not findings)

_(none yet)_

## Suggested order

_(none yet)_
