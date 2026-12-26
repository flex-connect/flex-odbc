# Concurrency audit — agreed findings

Cumulative ledger of concurrency-audit findings (`T` IDs). The audit covers
lock ordering, locks held across I/O, cancel/free/fetch races, `Send`/`Sync`,
atomics and memory ordering, async cancellation, task lifetime, and blocking in
async contexts.

The audit is read-only for source, tests, specs, baselines, configuration, and
queue state. Each accepted finding maps to one reviewable PR through the normal
roles. The two stage snapshots (`docs/concurrency/concurrency-map.md` and
`docs/concurrency/concurrency-review.md`) are git-ignored.

## Run header

- Date: not yet run.
- Base commit: —
- Inputs: none yet.
- Counts: **0 carried open, 0 closed this run, 0 new, 0 disputed.**

## Accepted

| ID | Sev | Category | Evidence | One line | Owning area |
|---|---|---|---|---|---|
| — | — | — | — | No findings recorded yet. | — |

## Cumulative rule

This ledger is append-only. A repeated or scheduled run must merge, not
replace. Re-verify every prior `T` ID, mark it `fixed` only with evidence, and
never renumber, reuse, or delete an ID. New findings continue the `T` numbering
from the highest ID in this file.

Run the audit with `.\scripts\audit.ps1 -Kind concurrency` or
`/concurrency-audit`. The guard is
`.\scripts\check-audit-deliverable.ps1 -Deliverable docs/concurrency/agreed-findings.md -Prefix T -BaselineRef HEAD`.
