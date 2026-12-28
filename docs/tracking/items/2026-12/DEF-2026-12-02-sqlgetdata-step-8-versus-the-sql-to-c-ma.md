---
id: DEF-2026-12-02-sqlgetdata-step-8-versus-the-sql-to-c-ma
kind: def
state: resolved
status_text: resolved
title: SQLGetData step 8 versus the SQL-to-C matrix on truncation SQLSTATE
date: 2026-12-02
track: odbc
order: 388
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLGetData
- Found by: reviewer, while reviewing the `SQLGetData` C conversions (Phase 2)
- Observed: the SQLGetData reference step 8 example (`1.234` to `1`) names
  `01004`, while the SQL-to-C Numeric table and the capture
  (`FLOAT 4.5` to `SQL_C_SLONG`) return `01S07`.
- Decision (architect): follow the SQL-to-C matrix and the capture — `01S07`
  for fractional truncation, `01004` only for right truncation of character
  data. `get_data_double_targets` pins `01S07`.
