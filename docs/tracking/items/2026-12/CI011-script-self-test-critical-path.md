---
id: CI011-script-self-test-critical-path
kind: issue
state: resolved
status_text: resolved (2026-12-31, task CI1, PR #1187)
title: Script self-tests (369 s) become near-critical after CI2/CI3
date: 2026-12-31
track: ci
priority: low
effort: S
rationale: Script self-tests (369 s) become near-critical after CI2/CI3
evidence: `.github/workflows/ci.yml:139-183` runs all script self-tests in one step (369 s) plus PSScriptAnalyzer (57 s); job total 401-551 s
action: Split queue-runner self-tests and script self-tests into two jobs
source: docs/ci/agreed-findings.md
updated: 2026-12-31
---

- Function: ci
- Found by: CI audit 2026-12-31 (`docs/ci/agreed-findings.md`).
- Observed: After CI2 and CI3, Script self-tests (~456 s) is the second longest job and near the critical path.
- Expected: Script self-tests split into two parallel jobs.
- Needed: Split queue-runner self-tests and script self-tests into two jobs.
- Task: CI1
- PR: #1187
- Resolved (2026-12-31, task CI1): `queue_runner_selftest` (`Queue runner self-tests`) runs the queue-runner switches; `scripts_selftest` (`Script self-tests`, required check) keeps the script/python self-tests and PSScriptAnalyzer.
