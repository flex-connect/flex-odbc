---
id: WFL015-wait-for-checks-no-rerun
kind: issue
state: resolved
status_text: resolved (2026-12-30, task W15, PR #1128)
title: `Wait-ForChecks` has no general failed-run rerun
date: 2026-12-27
track: workflow
priority: medium
effort: M
rationale: `Wait-ForChecks` has no general failed-run rerun
evidence: `scripts/queue-runner/delivery.ps1`, `docs/ai-assisted-development.md`
action: reword §9 row 667 to "dismisses a CodeQL-only failure and reruns that run once; otherwise waits within bounded budgets", or add a bounded rerun.
source: docs/workflow/agreed-findings.md
plan: PT-20
updated: 2026-12-31
---

- Evidence: `docs/ai-assisted-development.md:667` ("reruns a failed run a
  limited number of times"); `scripts/queue-runner/delivery.ps1:1706-1837` has
  no general rerun; `gh run rerun` appears only at `:342,346` in the CodeQL
  dismissal path.
- Problem: the doc promises a bounded rerun for CI flakes; the code only reruns
  for CodeQL dismissal.
- Smallest fix: reword §9 row 667 to "dismisses a CodeQL-only failure and reruns
  that run once; otherwise waits within bounded budgets", or add a bounded
  rerun.
- Scope: one docs-only PR (or one PR in `delivery.ps1` plus a self-test).
- Status: open (new, W15).
- PR: #1128
- Resolved (2026-12-30, task W15): `docs/ai-assisted-development.md` §9
  CI-flake row now says the runner dismisses a CodeQL-only failure and reruns
  that run once, otherwise waits within bounded budgets; no code change.
