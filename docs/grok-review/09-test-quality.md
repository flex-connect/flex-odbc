# Test-quality audit

Date: 2026-12-30
Commit: `3e5420a80c81cf06330d6d0d114c1725a880854b`
Skill: `.claude/skills/test-quality-audit/SKILL.md`
Tracked ledger (read only): `docs/testing/agreed-findings.md`

## Scope and method

Stages ran in order. The skill forbids builds and test runs. Open Q items were read from the ledger. Q7, Q12, and Q13 status lines were read. The test bodies were not all re-opened.

## Findings

No Critical, High, or Medium finding is still open. Q1–Q6 are marked resolved.

### Low

#### TQ-L1 — two perf tests stay ignored

- Severity: Low
- Tracking: ALREADY TRACKED `Q7`
- Evidence (inferred): `docs/testing/agreed-findings.md:224` says Q7 is open. The test files were not re-read.
- Impact: Java/H2 baseline and DLL trust-root parity assertions never run.
- Fix: run them in CI with the needed inputs, or mark them manual.
- Effort: M

#### TQ-L2 — fixture-freeze check is not a CI gate

- Severity: Low
- Tracking: ALREADY TRACKED `Q12`
- Evidence (inferred): `docs/testing/agreed-findings.md:303` says Q12 is open. CI was not re-read.
- Impact: a hand edit of a frozen spec or baseline in a normal PR may not fail CI.
- Fix: run `check-fixture-freeze.ps1` on pull requests.
- Effort: S

#### TQ-L3 — some script self-tests are not in CI

- Severity: Low
- Tracking: ALREADY TRACKED `Q13`
- Evidence (inferred): `docs/testing/agreed-findings.md:305-317` says Q13 is open.
- Impact: a broken self-test in those scripts can go unseen.
- Fix: add the hermetic self-tests to the CI list, or document why they stay local.
- Effort: S

## Counts

| Severity | New | Already tracked | Update of tracked |
|---|---|---|---|
| Critical | 0 | 0 | 0 |
| High | 0 | 0 | 0 |
| Medium | 0 | 0 | 0 |
| Low | 0 | 3 | 0 |

Low findings listed: 3. None cut.
