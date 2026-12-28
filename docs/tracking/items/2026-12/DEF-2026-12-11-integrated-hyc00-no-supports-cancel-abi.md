---
id: DEF-2026-12-11-integrated-hyc00-no-supports-cancel-abi
kind: def
state: resolved
status_text: resolved (2026-12-15, task `8-sql-cancel-without-support`)
title: Integrated HYC00 (no `supports_cancel`) ABI case is infrastructure-bound
date: 2026-12-11
track: docs
order: 131
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: docs
- Found by: task-coder, task `8-oauth-integrated-auth`; confirmed by the
  architect after the reviewer flagged the missing test.
- Observed: the frozen spec names
  `cancel_handle_without_supports_cancel_reports_hyc00`, but the shared server
  SDK (`crates/flex-odbc-server/src/service.rs:129-134`) rewrites
  `HelloResponse.supports_cancel = true` after every hello handler. The ABI
  tier spawns the mock binary, and the mock binary is built on that same server
  SDK, so its hello gating never reaches the host either. A focused attempt
  (outcome `hold`, no `MOCK_SIDECAR_AUTH_INTEGRATED_CANCEL`) returned
  `SQL_SUCCESS` from `SQLCancelHandle(SQL_HANDLE_DBC, ...)`, not `HYC00`.
- Expected: the generic no-cancel path is already unit-tested in
  `sdk/src/odbc/ffi/cancel.rs` (`plan_cancel`); the integrated family shares it.
- Needed: an ABI-level no-cancel case needs a server SDK mode that can withhold
  `supports_cancel` (a shared protocol change outside this task), or a test
  server that bypasses the shared service layer. No integrated-specific
  behavior is missing.
- Resolved (2026-12-15, task `8-sql-cancel-without-support`): the shared SDK's
  public `ServerConfig.advertise_cancel` (default `true`) now drives
  `HelloResponse.supports_cancel` after every hello handler, and the mock maps
  `MOCK_SIDECAR_WITHHOLD_CANCEL` to `false`. The ABI case
  `cancel_handle_without_supports_cancel_reports_hyc00` passes: the in-flight
  integrated connect cancel returns `SQL_ERROR` with no DBC diagnostic (`HYC00`
  is the unit-tested capability classification), sends no cancel frame, and the
  connect keeps its `HYT00` deadline. No proto field or `PROTOCOL_VERSION`
  change.
