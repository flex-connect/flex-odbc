---
id: DEF-2026-12-16-the-nightly-ratio-gate-is-blind-to-a-mac
kind: def
state: resolved
status_text: resolved (2026-12-20, perf-calibration-phase)
title: The nightly ratio gate is blind to a machine-wide slowdown
date: 2026-12-16
track: ci
order: 80
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: ci
- Found by: architect, while `feat/nightly-perf-gate` (the nightly DM gate)
- Observed: the nightly comparison divides each phase's p95 by the run's
  `env.parallel` phase, so a regression that slows the calibrator too — a
  slowdown confined to the parallel path, or one that slows every phase
  uniformly — leaves every ratio unchanged and is not gated. The absolute
  per-phase deltas stay in the report, so a reader sees it, but no run fails.
- Expected: a calibration measurement that does not run through the driver.
- Fix: add a host-side calibration phase to the mock and sidecar workloads
  (fixed CPU work in the benchmark process, no driver call) and normalize by
  it, so driver-wide slowdowns raise the ratios. It changes the phase tables,
  the baselines, and the phase-count assertions in the perf specs.
- Resolved: the mock and sidecar workloads now run a host-side calibration
  phase (`mock.calibrate.cpu` / `sidecar.calibrate.cpu`) of fixed CPU work in
  the benchmark process with no driver call, no I/O, and no allocation, and
  `report::compare` takes a calibrator preference list (`*.calibrate.cpu` then
  `*.env.parallel`) so a baseline that predates the new phase still normalizes
  by `env.parallel`. `tools/perf/baselines/java-h2.json` was regenerated on
  the calibration machine with 12 phases and `sidecar.calibrate.cpu`; the
  runner-tagged DM baselines (`mock-dm.json`, `java-h2-dm.json`) pick up the
  new calibrator on the operator refresh.
