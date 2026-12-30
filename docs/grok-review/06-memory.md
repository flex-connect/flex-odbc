# Memory audit

Date: 2026-12-30
Commit: `3e5420a80c81cf06330d6d0d114c1725a880854b`
Skill: `.claude/skills/memory-audit/SKILL.md`
Tracked ledger (read only): `docs/memory/agreed-findings.md`

## Scope and method

Stages ran in order. The skill forbids builds, tests, and profiles. Open item G3-4 was re-read. M7 was re-read because a later commit claimed a cap. Other fixed M and G3 items were not all re-opened.

## Findings

No Critical, High, or Medium finding is still open in the ledger. M10 was medium and is marked fixed; it was not re-read.

### Low

#### ME-L1 — sidecar disconnect does not state that it frees statements

- Severity: Low
- Tracking: ALREADY TRACKED `G3-4`
- Evidence (inferred): the ledger says `proto/connection.proto:24-27` still has no statement-free contract, and `docs/developer/sidecar-guide.md` still does not say disconnect frees statements. This run did not re-open those two files. The item remains open in `docs/tracking/items/2026-12/G3-4.md`.
- Impact: a sidecar author can leak server cursors if disconnect does not drop statements. The host may already free them; that contract is still implicit.
- Fix: write the contract in the proto comment and the sidecar guide, and add a statement-count test.
- Effort: S

## Prior findings re-check

| ID | Ledger status | This run |
|---|---|---|
| M1–M14 | fixed | M7 re-read: `sdk/src/sidecar.rs:263` has `MAX_DEFERRED_NOTICES = 64`. Other M items not re-read. |
| G3-4 | still open | still open; evidence inferred from the ledger and the tracking item |
| G3-1–G3-3, G3-5–G3-7, G3-X1–G3-X3 | fixed | not re-read |

## Counts

| Severity | New | Already tracked | Update of tracked |
|---|---|---|---|
| Critical | 0 | 0 | 0 |
| High | 0 | 0 | 0 |
| Medium | 0 | 0 | 0 |
| Low | 0 | 1 | 0 |

Low findings listed: 1. None cut.
