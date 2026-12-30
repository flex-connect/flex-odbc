# Concurrency audit

Date: 2026-12-30
Commit: `3e5420a80c81cf06330d6d0d114c1725a880854b`
Skill: `.claude/skills/concurrency-audit/SKILL.md`
Tracked ledger (read only): `docs/concurrency/agreed-findings.md`

## Scope and method

Stages ran in order: lock and race map, evaluator check, reconciliation. No build or test was run. The skill forbids that.

Open item T7 was re-read. T6 was rejected on this commit (`#1152`) and is not an open finding. Fixed items T1–T5 and T8–T10 were not all re-read.

## Findings

No Critical, High, or Medium finding was re-verified as still open.

### Low

#### CN-L1 — Java idle-close future is published without sync

- Severity: Low
- Tracking: ALREADY TRACKED `T7`
- Evidence (verified): `samples/java-sample/src/main/java/dev/flexconnect/odbc/server/GrpcServer.java:249-265`. `scheduleIdleClose` stores the task in `future[0]` after `scheduleWithFixedDelay`. The task reads `future[0]` with no lock or atomic. The ledger cited an older 10 ms initial delay; the current call uses `IDLE_RECHECK_MILLIS` for both delays.
- Impact: if the task runs before the assignment, it can miss the cancel and keep waking. This is still a needs-measurement claim. The measurement was not run.
- Fix: publish the future through `AtomicReference` and cancel through that reference.
- Effort: S

## Prior findings re-check

| ID | Ledger status | This run |
|---|---|---|
| T1–T5, T8–T10 | fixed | not re-read in full |
| T6 | rejected on `#1152` | not re-opened |
| T7 | open | still open, verified; line evidence refreshed |

## Counts

| Severity | New | Already tracked | Update of tracked |
|---|---|---|---|
| Critical | 0 | 0 | 0 |
| High | 0 | 0 | 0 |
| Medium | 0 | 0 | 0 |
| Low | 0 | 0 | 1 |

Low findings listed: 1. None cut.
