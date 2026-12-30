# Security audit

Date: 2026-12-30
Commit: `3e5420a80c81cf06330d6d0d114c1725a880854b`
Skill: `.claude/skills/security-audit/SKILL.md`
Tracked ledger (read only): `docs/security/agreed-findings.md`

## Scope and method

Stages ran in order. The skill asks for dismissed CodeQL alerts via `scripts/codeql-alerts.ps1`. PowerShell was not installed on this host, and the alert list was not fetched. Open policy items S5 and S14 were re-read. Fixed S6, S7, S10, and S11 were not re-opened in full.

No secret value was printed.

## Findings

No Critical, High, or Medium finding is still open. S6, S10, and S11 are marked fixed.

### Low

#### SE-L1 — CI `cargo deny` still omits `bans`

- Severity: Low
- Tracking: ALREADY TRACKED `S5`
- Evidence (verified): `.github/workflows/ci.yml:220` runs `cargo deny check advisories licenses sources`. The policy text still says CI runs the same scan. The owner decided on 2026-12-27 that the bare check stays and a docs task is pending.
- Impact: a banned crate can pass CI if it is not caught by advisories, licenses, or sources.
- Fix: either add `bans` to the CI command, or change the policy text to match CI.
- Effort: S

#### SE-L2 — Dependabot minor and patch updates still auto-merge

- Severity: Low
- Tracking: ALREADY TRACKED `S14`
- Evidence (verified): `.github/workflows/dependabot-auto-merge.yml:20-33` enables auto-merge for every Dependabot pull request.
- Impact: a bad minor update can land after checks, with no human review.
- Fix: require a human review, or record this as accepted policy.
- Effort: S

#### SE-L3 — dismissed alerts and fuzz coverage were not re-listed

- Severity: Low
- Tracking: ALREADY TRACKED `S1`, `S8`, `S9`
- Evidence (inferred): the ledger still marks S1, S8, and S9 open. This run did not re-read those files and did not list CodeQL alerts.
- Impact: a dismissed alert or a missing scan may still be open. That is not re-proven here.
- Fix: re-run the alert list and the supply-chain check on a Windows host with `pwsh`.
- Effort: S

## Counts

| Severity | New | Already tracked | Update of tracked |
|---|---|---|---|
| Critical | 0 | 0 | 0 |
| High | 0 | 0 | 0 |
| Medium | 0 | 0 | 0 |
| Low | 0 | 5 | 0 |

Low findings listed: 3 groups covering 5 tracked IDs. None cut.
