---
id: DEF-2026-12-08-stale-dm-tier-references-after-the-dm-ti
kind: def
state: resolved
status_text: resolved (2026-12-09 closeout)
title: Stale `dm-tier` references after the DM tier moved into `build-test`
date: 2026-12-08
track: docs
order: 203
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: docs
- Found by: reviewer, while reviewing `5-ci-optimize-workflow` (Phase 5)
- Observed: `build-test` now runs the Driver Manager steps and `dm-tier` is a
  required-check gate, but `BUILD.md:57`, `docs/odbc-support.md:38`,
  `scripts/build-sdk.ps1:6`, and `scripts/test-dm.ps1:2` still describe a
  separate DM job. The resolved `dm-tier` entries below and
  `docs/test-specs/phase-6/dm-ci.md` are historical records of the original
  job.
- Expected: the current-facing references should name `build-test` as the DM
  runner and the `dm-tier` gate as the check-name holder.
- Needed: a follow-up documentation pass; outside this task's `touches`
  (`.github/workflows/ci.yml`, `DEVELOPMENT.md`).
- Resolved (2026-12-10, task `7-docs-stale-deferred-entries`): the
  `d0e803d` docs pass fixed all four current-facing references. All four name
  `build-test` as the DM runner; `BUILD.md`, `docs/odbc-support.md`, and
  `scripts/test-dm.ps1` also name the `dm-tier` check name as a gate that
  depends on it. `docs/test-specs/phase-6/dm-ci.md` stays as the historical
  record of the original DM job.
- Correction (2026-12-10): the #334 test-job split replaced `build-test` with
  `build`, `test`, and `abi`, and moved the Driver Manager steps to the end of
  `abi`. The current-facing references now name `abi` as the DM runner and
  `changes`, `build`, `test`, and `abi` as the gate's needs.
