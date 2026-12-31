---
id: CI5
kind: issue
state: resolved
status_text: resolved (2026-12-31, task CI1)
title: Four CI jobs lack timeout-minutes
date: 2026-12-31
track: ci
priority: medium
effort: S
rationale: Four CI jobs lack timeout-minutes
evidence: `.github/workflows/ci.yml:44` (`changes`), `:1152` (`samples_rust`), `:1204` (`samples_csharp`), `:1242` (`samples_java`) have no `timeout-minutes`; the other 13 jobs set one
action: Add `timeout-minutes` (10 for `changes`, 20-30 for the samples)
source: docs/ci/agreed-findings.md
updated: 2026-12-31
---

- Function: ci
- Found by: CI audit 2026-12-31 (`docs/ci/agreed-findings.md`).
- Observed: A hung sample job holds the run for up to the 360-minute default.
- Expected: Every job sets `timeout-minutes`.
- Needed: Add `timeout-minutes` (10 for `changes`, 20-30 for the samples).
- Resolved (2026-12-31, task CI1): `changes` sets 1, `samples_rust`/`samples_csharp`/`samples_java` set 5, `perf_tests` and `queue_runner_selftest` set 10, and every job sets `timeout-minutes`; values sized from CI run history (Change detection 7-11 s, samples 61-110 s, perf 145-227 s, queue-runner self-tests 259-260 s).
