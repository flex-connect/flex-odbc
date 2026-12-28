---
id: DEF-2026-12-13-nightly-driver-manager-perf-job-starts-r
kind: def
state: resolved
status_text: resolved (2026-12-20, #721)
title: Nightly Driver Manager perf job starts report-only
date: 2026-12-13
track: docs
order: 110
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: docs
- Found by: architect, while `0-perf-dm` (nightly Driver Manager perf job)
- Observed: `docs/adr/0016-performance-benchmarking.md` §5 now schedules a
  non-required `Driver Manager perf (nightly)` job that runs `--target mock
  --dm` and `--target sidecar --dm` with `scripts/perf.ps1 -Dm -Provision`,
  machine-tagged with `dm_version` and `driver_registered`. This task checks in
  no `tools/perf/baselines/<target>-dm.json` and passes no `-Compare`/`-Enforce`
  (the lane has no driver registration), so the job runs report-only and
  publishes the JSON reports and stderr logs as artifacts.
- Expected: ADR 0016 §4/§5 and the 20-consecutive-green-enforced-run promotion
  rule; a DM baseline is reviewed like any other machine-tagged baseline, and
  `dm_version` follows the `windows-latest` image.
- Needed: the owner decides when to check in reviewed DM baselines and whether
  the nightly job is promoted to an enforced or required check. Until then the
  job stays report-only and no DM number gates.
- Resolved: #721 (`c821497f`) checked in the machine-tagged DM baselines
  (`tools/perf/baselines/mock-dm.json`, `java-h2-dm.json`) and made the nightly
  `perf_dm_nightly` job enforce them on the schedule with `-Compare -Enforce
  -RequireMatch`; a machine-tag mismatch now exits 4 instead of silently
  disabling the gate. The stale phase counts in the checked-in baselines are
  tracked separately by DEF-2026-12-16-the-checked-in-mock-driver-manager-basel.
