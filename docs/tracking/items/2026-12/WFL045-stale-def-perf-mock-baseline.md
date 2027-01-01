---
id: WFL045-stale-def-perf-mock-baseline
kind: grooming
state: resolved
title: stale-DEF warning for `PRF027-perf-mock-dm-baseline-stale`
date: 2026-12-27
track: workflow
rationale: stale-DEF warning for `perf-mock-dm-baseline-stale` is gone after #970 closed the DEF
evidence: `backlog-scan.json` reports no stale-def warning for `perf-mock-dm-baseline-stale`; `docs/deferred/archive/2026-12.md:49-76`
source: docs/deferred/backlog-audit.md
updated: 2026-12-27
---

- Evidence: the scan at `d3eca0f6` reported the stale-def warning; #970
  (`d3eca0f6`) refreshed `tools/perf/baselines/mock-dm.json` to the 28
  `mock::PHASES` names and removed the legacy-prefix allowance, and the DEF is
  resolved in `docs/deferred/archive/2026-12.md:49-76`. The scan at `2120401d`
  reports no warning for it.
- Smallest action: none; closed.
