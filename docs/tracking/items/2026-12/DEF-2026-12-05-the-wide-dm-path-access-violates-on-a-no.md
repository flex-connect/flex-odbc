---
id: DEF-2026-12-05-the-wide-dm-path-access-violates-on-a-no
kind: def
state: resolved
status_text: resolved (2026-12-24, task sql-native-sql-w-invalid-handle-direct-ffi, PR #981)
title: the wide DM path access-violates on a non-null invalid DBC
date: 2026-12-05
track: odbc
order: 326
rationale: resolved by task sql-native-sql-w-invalid-handle-direct-ffi; the direct-FFI host-local test pins `SQL_INVALID_HANDLE` for a freed and never-issued DBC and the wide DM crash is DM-owned
evidence: `docs/deferred/archive/2026-12.md:7350-7371`, `test-harness/tests/sql_normalization_passthrough.rs:721`
source: docs/deferred/archive/2026-12.md
updated: 2026-12-31
---

- Function: SQLNativeSql
- Found by: task-tester, while capturing `SQLNativeSqlW`
- Observed: `SQLNativeSqlW` through `odbc32.dll` with a disconnected-then-freed
  DBC, or a token it never issued, crashes with `0xC0000005` during a full
  capture; the ANSI `SQLNativeSql` returns `SQL_INVALID_HANDLE` for the same
  sequence. A null handle is screened correctly.
- Expected: undefined behavior; the case is Driver-Manager-screened and
  reference-only.
- Needed: no wide after-free scenario; `native_sql_w_null_handle` pins
  `SQL_INVALID_HANDLE`. Revisit only if a direct-FFI assertion needs it.
- Task: sql-native-sql-w-invalid-handle-direct-ffi
- PR: #981
- Resolved (2026-12-24, sql-native-sql-w-invalid-handle-direct-ffi): the
  Windows Driver Manager access violation on the wide path is DM-owned (it
  dereferences the stale handle before calling the driver), so the catalog
  keeps no wide after-free scenario and `native_sql_w_null_handle` stays the
  reference-only DM capture. Direct FFI bypasses the DM: the host's wide path
  shares the ANSI `DbcCtx::resolve` handle gate and returns
  `SQL_INVALID_HANDLE` for a disconnected-then-freed DBC and a never-issued
  token, sending no sidecar request (the ANSI form matches). The host-local
  test `native_sql_w_invalid_handle_direct_ffi` in
  `test-harness/tests/sql_normalization_passthrough.rs` pins both handles and
  the ANSI parity.
