---
id: DEF-2026-12-24-perf-mock-dm-baseline-stale
kind: def
state: resolved
status_text: resolved (2026-12-24, perf-dm-baseline-refresh)
title: checked-in `mock-dm.json` still has the 21-phase mock list after the mock target grew to 28 phases
date: 2026-12-24
track: performance
order: 7
rationale: resolved by #970; `mock-dm.json` refreshed to 28 phases and the legacy-prefix allowance removed
evidence: `docs/deferred/archive/2026-12.md:49-76`, #970 (`d3eca0f6`)
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: perf tooling (`tools/perf/baselines/mock-dm.json`, nightly DM compare)
- Task: perf-mock-phases
- Found by: task-tester, while writing the `perf-mock-phases` fixture.
- Observed: the mock target grows from 21 to 28 phases (new `mock.execute.param`,
  `mock.getdata.small.steady`, `mock.bindcol.small.steady`,
  `mock.catalog.tables1000`, `mock.columns200.fetch`, `mock.block.fetch`,
  `mock.block.fetch_scroll`; renamed `mock.scan.getdata.page100` and
  `mock.scan.bindcol.page100`). `tools/perf/baselines/mock-dm.json` still lists
  the 21 old mock phase names, and refreshing a DM baseline needs an elevated
  `perf.ps1 -Dm` run that the lane cannot perform.
- Expected: `mock-dm.json` carries the 28 mock phases in `mock::PHASES` order so
  the nightly DM compare can compare every phase and gate the new report-only
  phases once their baseline p95 is recorded.
- Needed: an elevated operator refresh of `tools/perf/baselines/mock-dm.json`
  through the nightly `perf-benchmark.yml` report-only dispatch and the
  capture-and-refresh steps in `docs/test-specs/phase-0/perf-dm-nightly.md`.
  Until then `report::dm_baselines_are_valid` accepts the checked-in 21-phase
  baseline as a prefix of `mock::PHASES`, and the nightly DM compare reports the
  missing phases as a hard failure (exit 1). The tester does not hand-edit the
  baseline.
- Resolved (2026-12-24, perf-dm-baseline-refresh): the 2026-12-24 nightly
  artifact refreshed `tools/perf/baselines/mock-dm.json` to the 28
  `mock::PHASES` names and `tools/perf/baselines/java-h2-dm.json` to the 12
  `sidecar::PHASES` names, both with `tolerance_percent: 200.0` and the current
  machine-tag keys; `report::dm_baselines_are_valid` now requires the exact
  phase order (the legacy-prefix allowance is removed), and the nightly DM
  compare compares every phase.
