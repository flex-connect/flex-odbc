---
id: DEF-2026-12-15-nightly-perf-job-is-report-only-and-cann
kind: def
state: resolved
status_text: resolved (2026-12-16, `feat/nightly-perf-gate`)
title: Nightly perf job is report-only and cannot detect a regression
date: 2026-12-15
track: ci
order: 99
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: ci
- Found by: architect, while `fix/perf-ci-benchmark-step` (the benchmark
  smoke-test cost fix)
- Observed: `perf_dm_nightly` runs `perf.ps1 -Target mock -Dm` and
  `-Target java/h2 -Dm` and uploads `perf-dm-reports`, but checked in no
  baseline, passed no `-Compare`/`-Enforce`, and kept no history, so it
  published numbers nobody compared. The scheduled run was also cancelled
  within minutes by the next push to `main` because `concurrency.group`
  keyed only on the ref; the group now includes `github.event_name` and a
  scheduled run is never cancelled, so the job can complete.
- Expected: ADR 0016 §4/§5 staged gating — a reviewed machine-tagged
  baseline, `-Compare`/`-Enforce`, and the 20-consecutive-green promotion
  rule.
- Resolved: ADR 0016 decision 9 and `feat/nightly-perf-gate`. The job enforces
  the checked-in baselines `tools/perf/baselines/mock-dm.json` and
  `java-h2-dm.json` with `-Compare -Enforce -RequireMatch`: a regression exits
  `3` and a machine tag that does not match exits `4`, and either fails the
  scheduled run instead of publishing an uncompared report. The comparison is
  normalized by the target's `env.parallel` phase and the CPU model is
  recorded but not matched, because the `windows-latest` pool mixes CPU models
  whose absolute p95s differ by up to 1.7x while the normalized ratios agree
  within about 10%. A `workflow_dispatch` trigger captures or refreshes a
  baseline. Failure notification needs no workflow code: GitHub sends
  scheduled-workflow notifications to the user who last modified the cron
  lines, at that account's notification email, so the public repository
  carries no address, mail action, or SMTP secret.
- Remaining (owner): promote the job to a required check under the §5 evidence
  rule, and tighten the tolerance from the spread of matched runs.
