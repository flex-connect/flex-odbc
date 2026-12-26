# Design-patterns audit — agreed findings

Cumulative ledger of design-patterns-audit findings (`DP` IDs). The audit
zooms in on module-level design: cohesion, coupling, state ownership, dispatch,
error types, and domain placement. It is not the architecture audit (which
owns system-level structure and the `F` ledger) and not a runtime-bug audit.

The audit is read-only for source, tests, specs, baselines, configuration, and
queue state. Each accepted finding maps to one reviewable PR through the normal
roles. The two stage snapshots (`docs/architecture/design-patterns-map.md` and
`docs/architecture/design-patterns-review.md`) are git-ignored.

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
replace. Re-verify every prior `DP` ID, mark it `fixed` only with evidence, and
never renumber, reuse, or delete an ID. New findings continue the `DP`
numbering from the highest ID in this file.

Run the audit with `.\scripts\audit.ps1 -Kind design-patterns` or
`/design-patterns-audit`. The guard is
`.\scripts\check-audit-deliverable.ps1 -Deliverable docs/architecture/design-patterns-agreed-findings.md -Prefix DP -BaselineRef HEAD`.
