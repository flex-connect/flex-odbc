---
id: DEF-2026-12-10-phase-5-specs-still-name-the-deleted-sdk
kind: def
state: resolved
status_text: resolved
title: Phase 5 specs still name the deleted `sdk/abi-tests/tests/exports.rs`
date: 2026-12-10
track: cross-cutting
order: 171
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: cross-cutting
- Found by: reviewer, during the `5-spec-exported-sweep` docs sweep
- Observed: the phase-4/phase-5 specs still name
  `sdk/abi-tests/tests/exports.rs::<test>` for per-function ABI tests. The ABI
  suite was split into domain files (`connect.rs`, `statement.rs`,
  `catalog.rs`, `diagnostics.rs`, `auth_abi.rs`, `export_table.rs`), so that
  path is stale. The `EXPORTED` sweep fixed the export-list references and the
  two catalog test paths it touched; the per-test references remain.
- Expected: specs name the domain test file that owns each test.
- Needed: a docs-only path sweep when those specs are next touched. No code
  change.
- Resolved: `5-docs-abi-test-paths` (`feat/docs-abi-test-paths`). Every
  `exports.rs` reference in the phase-2/4/5 specs now names the domain file that
  owns the test (`connect.rs`, `statement.rs`, `catalog.rs`, `diagnostics.rs`,
  or `auth_abi.rs`); the shared `wide`/`diagnostic_state` helpers name
  `common/mod.rs`; the renamed `unusable_config` fixture helper names
  `DriverConfigFixture::unusable()`. The one verbatim queue quote in
  `export-check-bidirectional.md` is historical and stays as written. No code
  change.
