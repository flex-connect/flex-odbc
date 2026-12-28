---
id: DEF-2026-12-06-direct-ffi-and-conformance-connect-tests
kind: def
state: resolved
status_text: resolved
title: Direct-FFI and conformance connect tests read the real ODBC.INI
date: 2026-12-06
track: tooling
order: 275
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: tooling
- Found by: coder, while implementing `6-setup-dsn-resolution`
- Observed: `sdk/abi-tests/tests/exports.rs` and the mock-conformance tests
  connect with `DSN=mock`, `DSN=café`, `DSN=😀`, and `DSN={a;b}}}` and assert
  the echoed string. With connect-time DSN resolution, each connect now reads
  HKCU/HKLM ODBC.INI; a developer machine with a user DSN of one of those names
  would resolve it and fail the raw-echo assertion. CI and a clean registry are
  green.
- Expected: direct-FFI tests are hermetic and never observe machine state.
- Needed: set `FLEX_ODBC_ODBCINI_ROOT` to a fresh empty root in the shared
  ABI/mock fixture, in a test-only PR. Low; no driver behavior change.
- Status (2026-12-08): the `FLEX_ODBC_CONFIG` half is resolved by
  `5-config-registry-only`, which replaced the file seam with the
  `FLEX_ODBC_ODBCINST_ROOT` registry fixture. The `FLEX_ODBC_ODBCINI_ROOT` half
  is resolved by `6-test-isolation-odbc-ini` (branch
  `feat/test-isolation-odbc-ini`): `DriverConfigFixture` now sets
  `FLEX_ODBC_ODBCINI_ROOT` to a fresh empty `HKCU` root and deletes it on drop.
