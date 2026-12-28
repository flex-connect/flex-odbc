---
id: DEF-2026-12-08-sql-odbc-ver-requires-an-open-connection
kind: def
state: resolved
status_text: resolved
title: `SQL_ODBC_VER` requires an open connection
date: 2026-12-08
track: odbc
order: 211
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLGetInfo
- Found by: task-coder, while implementing the `SQLGetInfo` defaults (Phase 4)
- Observed: after the default-value slice, InfoType 10 (`SQL_ODBC_VER`) returns
  the empty-string default only on an open connection. On an
  allocated-but-never-connected DBC and after a later disconnect it is
  `SQL_ERROR`/`08003`.
- Expected: the [SQLGetInfo
  reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetinfo-function?view=sql-server-ver17)
  `08003` row says only `SQL_ODBC_VER` can be returned without an open
  connection.
- Decision (architect): keep `is_host_owned` limited to the eight implemented
  values so the Windows DM's pre-connect probe path is unchanged. The DM 3.x
  classification work has since landed and probes `SQL_DRIVER_ODBC_VER`, not
  `SQL_ODBC_VER`, so this relaxation is a separate reference-conformance item
  with no DM dependency; it remains open and should be queued on its own.
- Needed: allow `SQL_ODBC_VER` on a never-connected DBC (and after disconnect)
  and pin it with a host-only test.
- Resolved (2026-12-12, task `6-sql-odbc-ver-open-connection`): `SQL_ODBC_VER`
  is now host-owned and answerable in both unconnected states, on an
  allocated-but-never-connected DBC and after a later `SQLDisconnect`, with the
  reference's empty-string default (`SQL_SUCCESS`, `StringLengthPtr` 0, no
  diagnostic). The other host-owned values stay pre-connect only and are
  `08003` after disconnect; forwarded values and defaults remain `08003` in
  both states. Pinned by host-only tests in
  `test-harness/tests/connection_get_info.rs` and
  `sdk/abi-tests/tests/connect.rs`, plus the `sdk/src/odbc/info.rs` unit test.
