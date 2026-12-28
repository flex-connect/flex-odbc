---
id: DEF-2026-12-02-sqlgetdata-argument-validation-deviation
kind: def
state: resolved
status_text: resolved
title: SQLGetData argument-validation deviations
date: 2026-12-02
track: odbc
order: 390
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLGetData
- Found by: reviewer, while reviewing the `SQLGetData` C conversions (Phase 2)
- Observed: NULL data with a null `StrLen_or_IndPtr` returned `SQL_SUCCESS`
  instead of the reference's `22002`, and a null `TargetValuePtr` with
  `BufferLength == 0` was accepted for character targets where the reference
  requires `HY009`. Both predated this slice and no capture covered them.
- Expected: [SQLGetData reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdata-function?view=sql-server-ver17),
  arguments and the `22002`/`HY009` rows.
- Resolution (2026-12-08): captured `get_data_null_indicator` (SQL Server
  returns `SQL_ERROR`/`22002`) plus `get_data_null_target` and
  `get_data_null_target_zero_length` (the Driver Manager returns
  `SQL_ERROR`/`HY009` at `BufferLength` 64 and 0). The result-set read now
  returns `22002` after the consumed-column `SQL_NO_DATA` check and without
  consuming the cell, and rejects a null character target at every
  `BufferLength`; the harness's zero-length read path allocates a non-null
  buffer. `get_data_null_indicator` replays green and is in the golden set;
  the two (DM) captures stay reference-only. See
  `docs/test-specs/phase-2/sql-get-data.md`.
