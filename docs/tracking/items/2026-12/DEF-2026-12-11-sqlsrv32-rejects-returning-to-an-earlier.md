---
id: DEF-2026-12-11-sqlsrv32-rejects-returning-to-an-earlier
kind: def
state: resolved
status_text: resolved (2026-12-23, task sql-get-data-deferred-closeout)
title: SQLSRV32 rejects returning to an earlier column with 07009
date: 2026-12-11
track: odbc
order: 142
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLGetData
- Found by: tester, while capturing the SQLGetData read state (Phase 2)
- Observed: `get_data_read_state_column_switch` reads column 1, then column 2,
  then column 1 again; SQLSRV32 returns `SQL_ERROR`/`07009` on the return to
  column 1. It does not advertise `SQL_GD_ANY_ORDER`. The host advertises
  `SQL_GD_ANY_COLUMN | SQL_GD_ANY_ORDER` and, per the reference, switching
  columns resets the read so the earlier column starts again.
- Expected: [SQLGetData reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdata-function?view=sql-server-ver17),
  "Retrieving Data with SQLGetData" and the `SQL_GD_ANY_ORDER` `SQLGetInfo`
  capability; the host follows the reference.
- Needed: `PENDING_REPLAY` with the deviation reason; do not drop
  `SQL_GD_ANY_ORDER` to match the capture.
- Resolved (2026-12-23, sql-get-data-deferred-closeout): accepted as a permanent
  documented deviation; the host advertises `SQL_GD_ANY_ORDER` and resets the
  read on a column switch per the reference, and the scenario stays
  `PENDING_REPLAY` with the deviation reason.
