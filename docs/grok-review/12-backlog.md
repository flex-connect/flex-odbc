# Backlog audit

Date: 2026-12-30
Commit: `3e5420a80c81cf06330d6d0d114c1725a880854b`
Skill: `.claude/skills/backlog-audit/SKILL.md`
Tracked store (read only): `docs/tracking/items/`

## Scope and method

The skill starts with `tools/backlog-dashboard/backlog_scan.py`, then cartographer, evaluator, and reconciliation. The scan writes `.local/queue/backlog-scan.json`. That scan was not run: this host has no `pwsh`, and the audit must not edit the item store.

This run read item front matter only. It counted states and listed non-terminal items. It did not re-judge every DEF against code.

Item store counts (verified by reading front matter):

- 593 items
- 541 resolved, 12 wontfix
- 31 open, 8 deferred, 1 accepted
- Non-terminal priority: 1 high, 9 medium, 30 low

## Findings

The backlog audit normally writes verdicts onto items. This run did not. Findings below are review notes only.

### High

#### BL-H1 — G8-7 is still high, but its evidence is stale

- Severity: High
- Tracking: ALREADY TRACKED `G8-7`. Update.
- Evidence (verified): `docs/tracking/items/2026-12/G8-7.md` still says the statement lifecycle is nine flags. `sdk/src/odbc/handles/statement.rs:632-659` now has a `StmtState` enum. Side flags remain (`:926-938`).
- Impact: the backlog points at an old defect shape, so a later task can "fix" the wrong thing.
- Fix: refresh the item evidence. Keep it open only for the residual side state.
- Effort: S

### Medium

#### BL-M1 — nine medium items are still non-terminal

- Severity: Medium
- Tracking: ALREADY TRACKED. IDs: `DEF-2026-12-24-perf-ci-stage2-compare-enforce`, `DEF-2026-12-29-sqlnumparams-bracketed-identifier-capture-deviation`, `G7-12`, `G7-13`, `G7-16`, `G7-17`, `G7-20`, `G7-22`, `G8-30`.
- Evidence (verified): front matter of those item files. Code for each item was not re-judged.
- Impact: medium work stays open without a fresh verdict from this run.
- Fix: run the backlog scan and re-verify each item before changing state.
- Effort: M

### Low

#### BL-L1 — thirty low items are still non-terminal

- Severity: Low
- Tracking: ALREADY TRACKED. The open low set includes `F27`, `F28`, `G3-4`, `G5-11`, `Q7`, `Q13`, `S1`, `S5`, `S8`, `S9`, `S14`, `T7`, `V5`–`V9`, `W7`, `W9`, `W20`, `W29`, and the deferred token and capture items.
- Evidence (verified): front matter listing. Individual code sites were checked only where another audit re-read them.
- Impact: low debt stays visible, but some evidence lines are old.
- Fix: refresh evidence when the matching audit ID is re-checked.
- Effort: M

#### BL-L2 — browse-connect still sends secrets in the connection string

- Severity: Low
- Tracking: ALREADY TRACKED `DEF-2026-12-24-browse-connect-pwd-residual` (state `accepted`)
- Evidence (inferred): the item title says `browse_connect` still sends `PWD`, `ApiKey`, and `AccessToken` in `in_connection_string`. The code was not re-read in this audit.
- Impact: a secret can remain on a path the owner already accepted.
- Fix: keep the accepted residual, or redact those keys if the owner reopens it.
- Effort: S

## Counts

| Severity | New | Already tracked | Update of tracked |
|---|---|---|---|
| Critical | 0 | 0 | 0 |
| High | 0 | 0 | 1 |
| Medium | 0 | 1 | 0 |
| Low | 0 | 2 | 0 |

The medium and low rows group many item IDs. The item count is 40 non-terminal items, not 4 findings.

Low findings listed: 2 groups. None cut.
