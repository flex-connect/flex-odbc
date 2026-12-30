# Workflow audit

Date: 2026-12-30
Commit: `3e5420a80c81cf06330d6d0d114c1725a880854b`
Skill: `.claude/skills/workflow-audit/SKILL.md`
Tracked ledger (read only): `docs/workflow/agreed-findings.md`

## Scope and method

Stages ran in order. Queue scripts are large, so this run re-read a few open claims and used the ledger for the rest. `docs/queue-lanes.md` was not read whole.

## Findings

No Critical or High finding is still open. W23 was high and is marked fixed in the ledger; that fix was not re-read.

### Medium

#### WF-M1 — read-only roles still have write-capable shells

- Severity: Medium
- Tracking: ALREADY TRACKED `G7-22` and related `G7-12`, `G7-13`
- Evidence (inferred): `docs/tracking/items/2026-12/G7-22.md`, `G7-12.md`, and `G7-13.md` are still open. The agent files were not fully re-read.
- Impact: a reviewer or cartographer can still change files if the shell is not denied.
- Fix: deny write tools and mutating git commands for read-only roles, and make the primary-checkout guard fail closed.
- Effort: L

### Low

#### WF-L1 — clippy command in CLAUDE.md still omits the perf crate exclude

- Severity: Low
- Tracking: ALREADY TRACKED `W28`
- Evidence (verified): `CLAUDE.md:38` and `CLAUDE.md:188` say `cargo clippy --workspace --all-targets -- -D warnings` with no `--exclude flex-odbc-perf`.
- Impact: a local clippy run can differ from the gate if the gate excludes that crate.
- Fix: make the documented command match `scripts/gate.ps1`.
- Effort: S

#### WF-L2 — architect follow-up text still says recovery

- Severity: Low
- Tracking: ALREADY TRACKED `W20`
- Evidence (verified): `.claude/agents/task-architect.md:156` still titles the path "Blocked-task recovery." The ledger says the code routes to the architect repair brief.
- Impact: the agent file and the runner can disagree on the follow-up path.
- Fix: align the agent file with the runner. Operator edit under `.claude/`.
- Effort: S

#### WF-L3 — other open workflow items were not re-read

- Severity: Low
- Tracking: ALREADY TRACKED `W7`, `W9`, `W16`, `W17`, `W29`, `W30`, `W31`
- Evidence (inferred): the ledger and tracking store still list these as open. This run did not re-read each site.
- Impact: doc and guard drift can remain. Severity stays low, as the ledger says.
- Fix: re-verify each ID on a host with `pwsh`, then close or refresh it.
- Effort: M

## Counts

| Severity | New | Already tracked | Update of tracked |
|---|---|---|---|
| Critical | 0 | 0 | 0 |
| High | 0 | 0 | 0 |
| Medium | 0 | 1 | 0 |
| Low | 0 | 9 | 0 |

Low findings listed: 3 groups covering 9 tracked IDs. None cut.
