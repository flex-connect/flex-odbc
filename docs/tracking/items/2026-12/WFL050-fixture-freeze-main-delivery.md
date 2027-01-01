---
id: WFL050-fixture-freeze-main-delivery
kind: grooming
state: resolved
status_text: resolved (2026-12-30, task WFL050-fixture-freeze-main-delivery, PR #1116)
title: the frozen-fixture rule is not enforced on the main delivery path
date: 2026-12-27
track: workflow
priority: high
effort: L
rationale: the frozen-fixture rule is not enforced on the main delivery path
evidence: Defect: the coder can edit `test-data/expected/*`, `docs/test-specs/`, or `PENDING_REPLAY` to make tests pass; the only defenses are prose, a PR checkbox, and a same-model reviewer. `Get-TriageFixRefusal`'s forbidden-path list applies only to triage fixes; the baseline marker check near `scripts/queue-runner.ps1:1894` matches words in the model's own text, not the diff.
action: `scripts/check-fixture-freeze.ps1 -FixtureCommit <sha>` fails if `git diff --name-only <fixture>..HEAD` touches `test-data/expected/`, `docs/test-specs/`, or `tools/sqlserver-baseline/Scenarios/` unless the commit carries a `Fixture-Revision: <reason>` trailer; call it from the runner before it accepts `reviewed`. In CI, fail a PR that changes `test-data/expected/*.json` without also changing a scenario under `tools/sqlserver-baseline/Scenarios/` or a `# query:` line.
source: docs/workflow/agreed-findings.md
plan: PT-21
updated: 2026-12-31
---

- Defect: the coder can edit `test-data/expected/*`, `docs/test-specs/**`, or
  `PENDING_REPLAY` to make tests pass; the only defenses are prose, a PR
  checkbox, and a same-model reviewer. `Get-TriageFixRefusal`'s forbidden-path
  list applies only to triage fixes; the baseline marker check near
  `scripts/queue-runner.ps1:1894` matches words in the model's own text, not
  the diff.
- Fix shape: `scripts/check-fixture-freeze.ps1 -FixtureCommit <sha>` fails if
  `git diff --name-only <fixture>..HEAD` touches `test-data/expected/`,
  `docs/test-specs/`, or `tools/sqlserver-baseline/Scenarios/` unless the
  commit carries a `Fixture-Revision: <reason>` trailer; call it from the
  runner before it accepts `reviewed`. In CI, fail a PR that changes
  `test-data/expected/*.json` without also changing a scenario under
  `tools/sqlserver-baseline/Scenarios/` or a `# query:` line.
- Correction: the fallback must not use the merge-base — it includes the
  fixture commit and would false-positive; the fallback must locate the
  fixture commit or fail closed (block) when the recorded SHA is absent.
- Disposition: accepted (high) → `11-fixture-freeze-guard`.
- Grok 2026-12-24: M8 (matched; runner path fixed, `-PrBase` PR mode not run
  by CI or the gate).
- PR: #1116
- Resolved (2026-12-30, task WFL050-fixture-freeze-main-delivery): the runner-side guard landed in #789; the CI `-PrBase` step in `.github/workflows/ci.yml` closes Q12.
