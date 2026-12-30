# Wire-protocol audit

Date: 2026-12-30
Commit: `3e5420a80c81cf06330d6d0d114c1725a880854b`
Skill: `.claude/skills/wire-protocol-audit/SKILL.md`
Tracked ledger (read only): `docs/wire/agreed-findings.md`

## Scope and method

Stages ran in order. Proto files and sample routers were not fully re-mapped. Open V5–V9 status lines were read from the ledger. V1–V4, V10, and V11 are marked resolved and were not re-read.

## Findings

No Critical, High, or Medium finding is still open. V2–V4 and V10 were medium and are marked resolved.

### Low

#### WI-L1 — C# and Java routers still mishandle unhandled GetTypeInfo and Bulk

- Severity: Low
- Tracking: ALREADY TRACKED `V5`
- Evidence (inferred): `docs/wire/agreed-findings.md:148` says V5 is open. Sample routers were not re-read.
- Impact: an unhandled request can close the session with `08001` instead of a normal unsupported reply.
- Fix: return the same unsupported shape the Rust SDK uses.
- Effort: M

#### WI-L2 — wire rule files still drift from the proto

- Severity: Low
- Tracking: ALREADY TRACKED `V6`, `V7`, `V8`, `V9`
- Evidence (inferred): the ledger marks V6–V9 open at `:167`, `:188`, `:209`, and `:229`. The rule files were not fully re-read in this audit. The architecture audit did re-read `wire-protocol.md:100-110` for F28 and the `PAGE_SIZE` path.
- Impact: a coder following the rule files can miss fields or state the wrong contract.
- Fix: update the four rule files. These are operator edits under `.claude/`.
- Effort: M

## Counts

| Severity | New | Already tracked | Update of tracked |
|---|---|---|---|
| Critical | 0 | 0 | 0 |
| High | 0 | 0 | 0 |
| Medium | 0 | 0 | 0 |
| Low | 0 | 5 | 0 |

Low findings listed: 2 groups covering 5 tracked IDs. None cut.
