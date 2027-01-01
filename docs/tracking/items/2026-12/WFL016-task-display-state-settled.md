---
id: WFL016-task-display-state-settled
kind: issue
state: resolved
status_text: resolved (2026-12-30, task W16, PR #1132)
title: `Get-TaskDisplayState` shows `blocked (triaging)` for settled retry-exhausted/refused
date: 2026-12-27
track: workflow
priority: low
effort: M
rationale: `Get-TaskDisplayState` shows `blocked (triaging)` for settled retry-exhausted/refused
evidence: `scripts/queue-runner/task-state.ps1`
action: add `^triage retry (budget exhausted|refused)` to the operator match in `Get-TaskDisplayState:26-28` and `:36`, or document the display.
source: docs/workflow/agreed-findings.md
plan: PT-20
updated: 2026-12-31
---

- Evidence: `docs/queue-lanes.md:395-398` ("`blocked (triaging)` ... while
  triage/recovery is still in progress"); `scripts/queue-runner/task-state.ps1:26-28,36`
  only match `^triage (escalate|skip|defer)`; `scripts/queue-runner/triage.ps1:959,968`
  set `last_error` to `triage retry refused`/`triage retry budget exhausted`
  and append a `triage` event, so `Test-TaskNeedsTriage` returns false
  (settled).
- Problem: the display says triaging though triage is settled.
- Smallest fix: add `^triage retry (budget exhausted|refused)` to the operator
  match in `Get-TaskDisplayState:26-28` and `:36`, or document the display.
- Scope: one PR in `scripts/queue-runner/task-state.ps1` plus a self-test.
- Status: open (new, W16).
- PR: #1132
- Resolved (2026-12-30, task W16): `Get-TaskDisplayState` matches
  `^triage retry (budget exhausted|refused)` in both `last_error` and the
  trailing `triage` progress event, so settled retry-exhausted/refused tasks
  display `blocked (operator)` (red); an in-progress retry stays
  `blocked (triaging)`. Self-test assertions in `display-state` in
  `scripts/queue-runner/selftest.ps1`.
