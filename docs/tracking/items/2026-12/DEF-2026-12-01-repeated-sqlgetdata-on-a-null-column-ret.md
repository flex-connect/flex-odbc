---
id: DEF-2026-12-01-repeated-sqlgetdata-on-a-null-column-ret
kind: def
state: resolved
status_text: resolved
title: Repeated SQLGetData on a NULL column returns SQL_NULL_DATA again
date: 2026-12-01
track: odbc
order: 400
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLGetData
- Found by: reviewer, while reviewing `SQLGetData` (Phase 2)
- Observed: `SQLGetData` in `sdk/src/odbc/ffi/statement.rs` returns
  `SQL_SUCCESS`/`SQL_NULL_DATA` on every call for a NULL cell; the reference says
  `SQL_NO_DATA` once all data for the column has been returned. The 2026-12-02
  capture `get_data_null_repeated` (NULL integer column, `SQL_C_SLONG`) shows SQL
  Server returns `SQL_SUCCESS`/`SQL_NULL_DATA` on the first read and
  `SQL_NO_DATA` on the second, agreeing with the reference.
- Expected: [SQLGetData reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdata-function?view=sql-server-ver17),
  "Retrieving Data with SQLGetData", steps 1-2.
- Resolution: the NULL path now installs a consumed read state for the column,
  so a second read with either the same or a different target type is
  `SQL_NO_DATA`, matching the reference's "all calls after the first". Per D18
  this was a separate fix, not part of the C-type conversion PR;
  `get_data_null_repeated` left `PENDING_REPLAY` and replays green.
