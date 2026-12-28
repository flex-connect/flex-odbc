---
id: DEF-2026-12-12-performance-gate-promotion-to-a-required
kind: def
state: resolved
status_text: resolved (2026-12-13)
title: Performance-gate promotion to a required CI check
date: 2026-12-12
track: docs
order: 118
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: docs
- Found by: architect, while `0-adr-migration-sections` (ADR 0016 amendment)
- Observed: ADR 0016 §5/§8 stage the `perf` job report-only, then enforced,
  then required; it stays outside `scripts/gate.ps1`.
- Expected: promotion after 20 consecutive green enforced runs across at least
  two runner images, and whether the nightly DM run ever gates. The owner also
  approves any tolerance change.
- Resolution: the owner fixed the initial enforced tolerance at a deliberately
  loose, provisional 50% p95, carried in the machine-tagged baseline and
  tightened independently per tag from the observed spread once at least a
  dozen matched-machine-tag runs exist. The CI `perf` job is the authoritative
  gate and is promoted under the existing 20-run / two-image rule; local runs
  stay report-only and never tune the CI baselines. The nightly DM run is not
  permanently report-only: it may be promoted under the same evidence rule
  once its machine tag (including Driver Manager version and driver
  registration) matches across 20 consecutive green enforced nightly runs;
  until then DM numbers are reported and compared only. The nightly DM job
  `0-perf-dm` is scheduled in the follow-on Java epic, not this epic. Recorded
  in ADR 0016 §4, §5, and §8 and implemented by `0-perf-core`.
