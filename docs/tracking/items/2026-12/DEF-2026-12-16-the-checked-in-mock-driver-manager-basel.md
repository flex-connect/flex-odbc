---
id: DEF-2026-12-16-the-checked-in-mock-driver-manager-basel
kind: def
state: resolved
status_text: resolved (2026-12-21, mock-dm-baseline-regen)
title: The checked-in mock Driver Manager baseline predates the two `mock.convert.*` phases
date: 2026-12-16
track: ci
order: 81
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: ci
- Found by: reviewer, while reviewing `perf-p15-datatype-conversion` (P15)
- Observed: P15 grows the mock target from 16 to 18 phases, but the checked-in
  `tools/perf/baselines/mock-dm.json` still records 16 and
  `report.rs`'s `dm_baselines_are_valid` asserts 16, so the nightly DM
  comparison silently skips `mock.convert.query` and `mock.convert.page`; the
  absolute numbers still print, but no DM run is gated on them.
- Expected: the checked-in DM baseline and its phase-count assertion cover the
  target's phase list, so the nightly `-Compare -Enforce` gates the two new
  phases.
- Fix: regenerate both runner-tagged DM baselines — `tools/perf/baselines/mock-dm.json`
  with an elevated `.\scripts\perf.ps1 -Target mock -Dm -Provision -VerifyCleanup
  -Out target\perf\mock-dm.json` and `tools/perf/baselines/java-h2-dm.json` with
  `.\scripts\perf.ps1 -Target java/h2 -Dm -Provision -VerifyCleanup -Out
  target\perf\java-h2-dm.json` — commit them, and update the
  `dm_baselines_are_valid` expected counts (16 → 21 mock, 11 → 12 sidecar) with
  the corresponding `docs/test-specs/phase-0/perf-dm-nightly.md` rows. The
  refreshed baselines carry the new host-side calibrator phase
  (`mock.calibrate.cpu` / `sidecar.calibrate.cpu`) instead of `env.parallel`.
  Operator-run because DM registration needs elevation; the P15 one-PR scope
  excludes the baselines.
- Resolved: `mock-dm-baseline-regen` refreshed both runner-tagged DM baselines
  from the perf-benchmark workflow run 50789118456: `mock-dm.json` carries 21
  phases with `mock.calibrate.cpu` and `java-h2-dm.json` carries 12 phases with
  `sidecar.calibrate.cpu`, both at tolerance 30.0; `dm_baselines_are_valid`
  asserts the full phase order against `mock::PHASES` / `sidecar::PHASES`.
