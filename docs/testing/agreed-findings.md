# Test-quality audit — agreed findings

Cumulative ledger of test-quality-audit findings (`Q` IDs). The audit covers
tautological or assertion-free tests, flaky timing and process-global state,
missing refusal and error-path coverage, baseline and `PENDING_REPLAY` drift,
tier placement, duplication across tiers, and test isolation.

The audit is read-only for source, tests, specs, baselines, configuration, and
queue state. Each accepted finding maps to one reviewable PR through the normal
roles. The two stage snapshots (`docs/testing/test-quality-map.md` and
`docs/testing/test-quality-review.md`) are git-ignored.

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
replace. Re-verify every prior `Q` ID, mark it `fixed` only with evidence, and
never renumber, reuse, or delete an ID. New findings continue the `Q` numbering
from the highest ID in this file.

Run the audit with `.\scripts\audit.ps1 -Kind test-quality` or
`/test-quality-audit`. The guard is
`.\scripts\check-audit-deliverable.ps1 -Deliverable docs/testing/agreed-findings.md -Prefix Q -BaselineRef HEAD`.
