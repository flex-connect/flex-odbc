---
id: DEF-2026-12-11-sqlsrv32-rejects-a-guid-target-on-a-null
kind: def
state: resolved
status_text: resolved (2026-12-23, task sql-get-data-deferred-closeout)
title: SQLSRV32 rejects a GUID target on a NULL column
date: 2026-12-11
track: odbc
order: 143
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLGetData
- Found by: coder, implementing the remaining SQL-to-C targets (Phase 2)
- Observed: `get_data_null_new_targets` reads a NULL INTEGER column with
  `SQL_C_GUID`; SQLSRV32 returns `SQL_ERROR`/`07006`, validating the
  target/source pair before the NULL check. The same scenario's
  `SQL_C_BINARY`, `SQL_C_NUMERIC`, and `SQL_C_INTERVAL_YEAR` reads return
  `SQL_SUCCESS` with `SQL_NULL_DATA`.
- Expected: [SQLGetData
  reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdata-function?view=sql-server-ver17),
  "Retrieving Data with SQLGetData", which handles NULL data first: the driver
  sets `*StrLen_or_IndPtr` to `SQL_NULL_DATA` and returns `SQL_SUCCESS` for
  every target. The host follows the reference.
- Needed: the scenario is `PENDING_REPLAY` with the deviation reason; do not
  validate the target/source pair before the NULL check.
- Resolved (2026-12-23, sql-get-data-deferred-closeout): accepted as a permanent
  documented deviation; the host handles NULL data before target/source
  validation per the reference, and the scenario stays `PENDING_REPLAY` with
  the deviation reason.
