---
id: CI025-perf-benchmark-tests-speedup
kind: issue
state: resolved
status_text: resolved (2027-01-01, PR #1229)
title: Perf benchmark tests take 204-236 s; shrink test datasets and iterations
date: 2027-01-01
track: ci
priority: medium
effort: M
rationale: the Perf benchmark tests step is the critical Unit tests job bottleneck, and its correctness tests pay full benchmark workloads (120 MB LOB, warm-up child, 1 s retry cooldown) they do not assert.
evidence: `.github/workflows/ci.yml` (`cargo test -p flex-odbc-perf -- --test-threads=1`); step durations 37.55 s (`dm_script`), 83.80 s (`local_acceptance`), 86.14 s (`mock_acceptance`); `local_report_covers_phases` spent 78 s in 26 phases x 3 retries x 1 s cooldown.
action: shrink test-only datasets and iterations, add test-only cooldown and warm-up overrides plus `--skip-lob` for tests that do not assert LOB, and keep LOB coverage in `convert_phase_sample_counts`.
source: operator note (2027-01-01)
updated: 2027-01-01
---

- Function: ci
- Found by: operator, reviewing CI step durations
- Observed: `Perf benchmark tests` (`cargo test -p flex-odbc-perf -- --test-threads=1`) took 37.55 s (`dm_script`), 83.80 s (`local_acceptance`), and 86.14 s (`mock_acceptance`). `local_report_covers_phases` alone spent 78 s in 26 phases x 3 retries x 1 s cooldown, and mock tests paid the 120 MB LOB workload and a warm-up child per run.
- Expected: correctness tests keep their coverage while running in seconds; the `Performance benchmark` job and its baselines are unchanged.
- Needed: shrink test-only datasets and iterations, add test-only cooldown and warm-up overrides plus `--skip-lob` for tests that do not assert LOB, and keep LOB coverage in `convert_phase_sample_counts`.
- Resolved (2027-01-01): added `FLEX_ODBC_PERF_RETRY_COOLDOWN_MS` and `FLEX_ODBC_PERF_NO_WARMUP` test-only overrides, `-SkipLob`/`--skip-lob` (mock only), reduced test iterations/warmup/scan-rows, and reduced p25 server iterations and the extended-fetch diagnostic rowset. Perf test step: `dm_script` 13.93 s, `local_acceptance` 2.11 s, `mock_acceptance` 15.33 s.
- PR: #1229
