# Agreed security findings

Status (2026-12-13): **the first security audit run is pending.** This file is
the tracked, cumulative ledger written by the security audit's reconciliation
stage (`security-audit` skill, stage 3). It was seeded by the tooling change
only; it records no findings yet, and this header is refreshed by the first real
run. Do not treat an empty ledger as evidence that no issue exists.

- Finding prefix: `S` (for example an `S` followed by a number). IDs are
  assigned by the first run and are never renumbered, reused, or deleted.
- Audit date: pending.
- Base commit: pending. This tooling branch was cut from `43dfaa5a`
  (`origin/main` has since advanced to `4d7baad3`; merge forward before the
  first run and record the commit the run actually audits).
- Inputs (pending run): `docs/security/security-map.md` (cartographer) and
  `docs/security/security-review.md` (evaluator). Both are git-ignored
  snapshots; this file is the only tracked deliverable.
- Policy source: `docs/security-review.md`, including its reviewer checklist
  and automated checks, plus the `CodeQL test-only alerts` section of
  `docs/queue-lanes.md`. The approved-false-positive table named by the
  implementation brief (the 2026-12-13 perf-tool row, landing with PR #568) is
  **not present at this base commit**. Until it lands, the standing operator
  approval of 2026-12-12 and the queue-lanes section are the current policy
  source; the first run must record that the table is absent rather than invent
  a row or date.
- Counts: **0 carried open, 0 closed this run, 0 new, 0 disputed,
  0 withdrawn, 0 rejected.** Cumulative: 0 findings.

## Accepted

| ID | Sev | Category | One line | Owning area |
| --- | --- | --- | --- | --- |
| — | — | — | No findings recorded; the first security audit run is pending. | — |

## Prior findings status

None; the first run establishes the ledger.

## Disputed — human decision required

None.

## Withdrawn (low, with evidence)

None.

## Rejected (non-actionable)

None.

## Accepted by design (not findings)

None recorded. The first run may record deliberate, documented choices here.

## Suggested order

None yet. The first run ranks accepted findings by security impact.

## Cumulative rule

A repeated or scheduled run reads this ledger first, re-verifies every prior
finding against the current tree, carries every unresolved finding forward with
refreshed `file:line` evidence, adds new findings with the next unused IDs, and
never drops, renumbers, or reuses an ID. After writing, run
`.\scripts\check-audit-deliverable.ps1 -Deliverable docs/security/agreed-findings.md -Prefix S`.
The audit never edits source, tests, specs, baselines, configuration, or policy,
and never dismisses or un-dismisses a CodeQL alert.
