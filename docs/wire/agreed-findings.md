# Wire-protocol audit — agreed findings

Cumulative ledger of wire-protocol-audit findings (`V` IDs). The audit covers
proto field numbers and wire types, backward and forward compatibility,
unknown fields and defaults, capability negotiation and version pinning, parity
across the Rust, C#, and Java server SDKs and the mock, and drift between the
wire rules and the proto.

The audit is read-only for source, tests, specs, baselines, configuration, and
queue state. Each accepted finding maps to one reviewable PR through the normal
roles. The two stage snapshots (`docs/wire/wire-map.md` and
`docs/wire/wire-review.md`) are git-ignored.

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
replace. Re-verify every prior `V` ID, mark it `fixed` only with evidence, and
never renumber, reuse, or delete an ID. New findings continue the `V` numbering
from the highest ID in this file.

Run the audit with `.\scripts\audit.ps1 -Kind wire-protocol` or
`/wire-protocol-audit`. The guard is
`.\scripts\check-audit-deliverable.ps1 -Deliverable docs/wire/agreed-findings.md -Prefix V -BaselineRef HEAD`.
