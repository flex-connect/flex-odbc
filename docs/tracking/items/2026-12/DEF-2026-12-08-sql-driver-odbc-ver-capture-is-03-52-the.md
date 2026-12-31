---
id: DEF-2026-12-08-sql-driver-odbc-ver-capture-is-03-52-the
kind: def
state: resolved
status_text: resolved (2026-12-24, task sql-documented-deviation-closeout, PR #983)
title: `SQL_DRIVER_ODBC_VER` capture is "03.52"; the host reports "03.50"
date: 2026-12-08
track: odbc
order: 209
rationale: resolved by task sql-documented-deviation-closeout; reference-first ODBC 3.5 host answers 03.50 (length 5) while the 03.52 capture stays a documented deviation matched by return only
evidence: `docs/deferred/archive/2026-12.md:4846-4873`, `test-harness/tests/connection_get_info.rs:90`, `sdk/abi-tests/tests/connect.rs:3521`
source: docs/deferred/archive/2026-12.md
updated: 2026-12-31
---

- Function: SQLGetInfo
- Found by: tester, task `6-driver-odbc-3-5` (Phase 6)
- Observed: the checked-in `get_info_driver_odbc_ver` scenario (SQLSRV32)
  records the text `"03.52"` and length 5. That is SQL Server's driver value.
- Expected: the [SQLGetInfo
  reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetinfo-function?view=sql-server-ver17)
  makes the driver choose `SQL_DRIVER_ODBC_VER` and requires 3.8 (or higher)
  only for a driver that supports C data type extensibility. flex-odbc targets
  ODBC 3.5, so its host-owned answer is `"03.50"`.
- Decision (architect): the host returns `"03.50"`; the capture stays as SQL
  Server's value and is never the host expectation. `get_info_driver_odbc_ver`
  matches only `["return"]`, and the client-simulator does not compare
  `SQLGetInfo` text, so the flex/portable scenario stays green with a `"03.50"`
  host and no `PENDING_REPLAY` entry is added.
- Needed: no baseline change; `scripts/build-sdk.ps1` registers
  `DriverODBCVer "03.50"` so the installed driver key mirrors the host value.
- Task: sql-documented-deviation-closeout
- PR: #983
- Resolved (2026-12-24, sql-documented-deviation-closeout): reference-first
  closeout; the reference makes `SQL_DRIVER_ODBC_VER` driver-defined and
  requires 3.8+ only for a driver with C data type extensibility, so the ODBC
  3.5 host answers `"03.50"` (length 5). Pinned by `connection_get_info` in
  `test-harness/tests/connection_get_info.rs` (ANSI exact `"03.50"`/length 5),
  `get_info_w_through_the_dll` in `sdk/abi-tests/tests/connect.rs` (wide exact
  `"03.50"`), `host_values_cover_the_implemented_information_types` in
  `sdk/src/odbc/info.rs`, the DM check in `test-harness/src/dm.rs`, and
  `DriverODBCVer = '03.50'` in `scripts/build-sdk.ps1`. The SQLSRV32 `"03.52"`
  capture stays a documented deviation in `get_info_driver_odbc_ver` (match
  `["return"]` only); no scenario, capture, or baseline change.
