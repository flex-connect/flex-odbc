# Memory audit — agreed findings

Current state (2026-12-15): the ledger is seeded and no memory audit has run
yet. Counts: **0 carried open, 0 closed this run, 0 new, 0 disputed, 0
withdrawn, 0 rejected, 0 needs-measurement.** Cumulative: 0 findings.

- Audit date: not yet run. Base commit at seed time: `6aa951e1`.
- Inputs: `docs/memory/memory-map.md` (memory-cartographer) and
  `docs/memory/memory-review.md` (memory-evaluator) are git-ignored snapshots;
  this file is the tracked deliverable.
- Method: `.claude/skills/memory-audit/SKILL.md`. Run it interactively with
  `/memory-audit`, or unattended with `.\scripts\audit.ps1 -Kind memory`, which
  snapshots the ledger, runs the audit, guards it against a lost prior ID, and
  commits the result after a pass; it never pushes.
- Evidence: every accepted finding carries one proof status — `code-path`,
  `existing-instrumentation`, or `needs-measurement`. A runtime claim is a
  measurement task with an exact command and threshold, never a proven leak
  until the measurement runs.
- Scope: the host `flex_odbc.dll` and its edges — `sdk/src` (handles, FFI,
  transport/session, result buffering, conversion, statics), the wire types in
  `crates/flex-odbc-proto`, the setup engine, and the instrumentation surfaces
  in `sdk/abi-tests`, `test-harness`, `scripts`, and `.github/workflows`.
- Out of scope: third-party crate internals, Windows heap/allocator internals,
  caller-owned ODBC buffers, the C#/Java/Rust sidecar sample servers, secret
  zeroization (security ledger), ownership-layer design shape (architecture
  ledger), and performance tuning.

## Accepted

None yet.

## Needs measurement

None yet.

## Disputed — human decision required

None.

## Withdrawn (low, with evidence)

None.

## Rejected (non-actionable)

None.

## Accepted by design (not findings)

None recorded yet. A later run records bounded-by-design rules here — for
example `PAGE_SIZE = 100`, one data request per environment, the 16-record
diagnostic ring, and the bounded discovery cache.

## Suggested order

None yet.
