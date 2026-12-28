---
id: DEF-2026-12-11-sql-c-default-for-sql-uniqueidentifier-r
kind: def
state: resolved
status_text: resolved (2026-12-23, task sql-get-data-deferred-closeout)
title: SQL_C_DEFAULT for SQL_UNIQUEIDENTIFIER: reference SQL_C_GUID vs capture SQL_C_CHAR
date: 2026-12-11
track: odbc
order: 140
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLGetData
- Found by: tester, while capturing the remaining SQL-to-C targets (Phase 2)
- Observed: `get_data_default_guid_deviation` reads a `uniqueidentifier`
  column with `SQL_C_DEFAULT`; SQLSRV32 returns the 36-character text form
  (`6F9619FF-8B86-D011-B42D-00C04FC964FF`, indicator 36). The default C data
  type appendix maps `SQL_GUID` to `SQL_C_GUID`.
- Expected: [Default C data types](https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/default-c-data-types?view=sql-server-ver17),
  which the host follows (16-byte `SQLGUID`).
- Needed: the scenario is `PENDING_REPLAY` with the deviation reason; the host
  expectation is the reference's `SQL_C_GUID` result.
- Resolved (2026-12-23, sql-get-data-deferred-closeout): accepted as a permanent
  documented deviation; the host resolves `SQL_C_DEFAULT` over
  `SQL_UNIQUEIDENTIFIER` to `SQL_C_GUID` per the appendix. The former
  `get_data_default_guid_deviation` scenario was dropped with the
  vendor-construct scenarios (phase-0 `sql-normalization.md`), so the
  GUID-default row is host-local.
