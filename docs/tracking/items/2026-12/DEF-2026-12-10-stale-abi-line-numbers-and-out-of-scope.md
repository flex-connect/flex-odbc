---
id: DEF-2026-12-10-stale-abi-line-numbers-and-out-of-scope
kind: def
state: resolved
status_text: resolved (2026-12-11, task `7-stale-abi-line-numbers`)
title: Stale ABI line numbers and out-of-scope spec paths remain
date: 2026-12-10
track: cross-cutting
order: 172
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: cross-cutting
- Found by: reviewer, during `5-docs-abi-test-paths`
- Observed: the phase-2/4/5 path sweep repointed every `exports.rs` reference
  at its owning domain file, but test-plan line numbers taken from the deleted
  file remain (for example `docs/test-specs/phase-5/sql-array-binding.md:972`,
  `sql-col-attribute-w.md:526`, `sql-column-privileges-w.md:603`,
  `sql-columns-w.md:496`, `sql-describe-col-w.md:412`,
  `sql-foreign-keys-w.md:568`), and the phase-6/phase-7 specs still name
  `sdk/abi-tests/tests/exports.rs` (`phase-6/config-bad-driver-diagnostic.md:245`;
  `phase-7/grpc-only-slice2-deadlines.md`, `grpc-only-slice3-fixtures.md`,
  `grpc-only-slice4-flip.md`, `sqlcancel-statement.md`). Those files were
  outside this task's phase-2/4/5 scope.
- Expected: line references name the current file's line or drop the number,
  and every spec names the owning domain file.
- Needed: a docs-only follow-up when the phase-6/phase-7 specs are next
  touched. No code change.
- Resolved: `7-stale-abi-line-numbers` (`fix/stale-abi-line-numbers`). Every
  stale ABI test-plan line reference in the phase-5 specs and the phase-6
  test-isolation spec now names the current test function's line in its owning
  ABI domain file (`statement.rs`, `catalog.rs`, `connect.rs`,
  `diagnostics.rs`, or `common/mod.rs` for a shared type alias or helper), and
  the stale inner line ranges are dropped. The phase-6/phase-7 specs name the
  owning domain file (`connect.rs`, `statement.rs`, `catalog.rs`,
  `diagnostics.rs`, `timeouts.rs`, or `auth_abi.rs`). Documentation-only; no
  code change.
