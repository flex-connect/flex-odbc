---
id: DEF-2026-12-07-conformance-test-files-still-mutate-the
kind: def
state: resolved
status_text: resolved
title: Conformance test files still mutate the environment without a guard
date: 2026-12-07
track: cross-cutting
order: 260
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: cross-cutting
- Found by: reviewer, while reviewing `5-test-env-raii` (F10)
- Observed: `sdk/abi-tests/tests/exports.rs` and `test-harness/src/lib.rs` now
  use the shared `EnvGuard`, but 15 files under `test-harness/tests/` still call
  `std::env::set_var`/`remove_var` directly (52 occurrences). For example,
  `statement_columns.rs:419-422` sets `MOCK_SIDECAR_SQLSTATE` and
  `MOCK_SIDECAR_MESSAGE` and removes them at `:445-448`, so a panic between the
  two leaks them into a later test.
- Expected: those files use `flex_odbc_test_support::EnvGuard`, as the ABI tests
  and the harness library now do.
- Needed: a follow-up test-only PR. F10's stated scope was the ABI tests and the
  harness library.
- Status (2026-12-08): resolved by `5-conformance-env-guard` (branch
  `feat/conformance-env-guard`). All 15 files and 52 sites now use
  `flex_odbc_test_support::EnvGuard`; the four test-local `EnvGuard` shadows are
  deleted. Test-only; no driver behavior change.
