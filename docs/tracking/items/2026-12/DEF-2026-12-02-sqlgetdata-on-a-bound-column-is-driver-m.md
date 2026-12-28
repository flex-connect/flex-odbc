---
id: DEF-2026-12-02-sqlgetdata-on-a-bound-column-is-driver-m
kind: def
state: resolved
status_text: resolved
title: SQLGetData on a bound column is Driver-Manager-screened
date: 2026-12-02
track: odbc
order: 367
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLBindCol
- Found by: tester, while capturing `SQLBindCol` (Phase 2)
- Observed: `bind_col_get_data_after_fetch` binds column 1, fetches, then calls
  `SQLGetData` for column 1; it returns `SQL_ERROR`/`07009`. SQL Server does
  not advertise `SQL_GD_BOUND` for `SQL_GETDATA_EXTENSIONS`, so the Driver
  Manager applies the bound-column restriction before the driver.
- Expected: the
  [SQLGetData reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdata-function?view=sql-server-ver17)
  marks the bound-column `07009` `(DM)` and permits bound-column reads only
  with `SQL_GD_BOUND`.
- Decision (architect): keep the host's existing `SQLGetData` behavior — it
  reads the buffered cell for the current row regardless of whether the column
  is also bound. The captured `07009` is a Driver-Manager/SQL Server
  restriction, so `bind_col_get_data_after_fetch` stays `flex`/`dm` and
  reference-only; the host adds no bound-column check.
- 3.x DM note (2026-12-07): once the pre-connect `SQLGetInfo` relaxation makes
  the DM classify flex-odbc as ODBC 3.x, the DM no longer screens the bound
  column; the driver reads the cell (the direct-ABI rule) and the DM tier
  accepts either with a `NOTE`. The `07009` capture remains the 2.x-DM
  behavior.
- Needed: none.
