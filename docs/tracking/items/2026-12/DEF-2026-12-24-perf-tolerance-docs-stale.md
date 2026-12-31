---
id: DEF-2026-12-24-perf-tolerance-docs-stale
kind: def
state: resolved
status_text: resolved (2026-12-24, task perf-tolerance-docs-stale, PR #964)
title: other perf specs and ADR 0016 still state the old 50%/30% p95 tolerance
date: 2026-12-24
track: docs
order: 9
source: docs/deferred/archive/2026-12.md
updated: 2026-12-31
---

- Function: docs
- Task: perf-tolerance-docs-stale
- Found by: task-reviewer, while reviewing `perf-measurement-integrity`.
- Observed: `docs/test-specs/phase-0/java-sidecar-perf-target.md` still states
  the provisional 50% p95 tolerance and a default `tolerance_percent: 50.0`,
  `docs/test-specs/phase-0/perf-dm-nightly.md` still states the default 50.0,
  and ADR 0016 §4/§8 still record a 30% tolerance. The shared contract in
  `docs/test-specs/phase-0/perf-local.md` now sets the default to 200% with an
  optional per-phase `tolerance_percent` override.
- Expected: the shared tolerance contract in `perf-local.md` applies to every
  target; the other specs and the ADR should state the same default.
- Needed: refresh the stale tolerance statements in the two specs and amend
  ADR 0016 §4/§8; out of scope for `perf-measurement-integrity`.
- PR: #964
- Resolved (2026-12-24, perf-tolerance-docs-stale): `java-sidecar-perf-target.md`
  and `perf-dm-nightly.md` now state the shared 200% default p95 tolerance with
  the per-phase `tolerance_percent` override (and the checked-in `java-h2.json`
  baseline's 200.0 value), and ADR 0016 §2/§4/§8/§9 state the same default; the
  checked-in DM baselines keep their recorded 30.0 until the operator-run
  `DEF-2026-12-24-perf-mock-dm-baseline-stale` refresh. Docs-only; no code,
  baseline, or test change.
