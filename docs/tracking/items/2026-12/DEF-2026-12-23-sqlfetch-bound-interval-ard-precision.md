---
id: DEF-2026-12-23-sqlfetch-bound-interval-ard-precision
kind: def
state: resolved
status_text: resolved (2026-12-24, task bound-column-ard-precision-overrides, PR #955)
title: SQLFetch bound-column interval conversion ignores the ARD precision overrides
date: 2026-12-23
track: odbc
order: 18
source: docs/deferred/archive/2026-12.md
updated: 2026-12-31
---

- Function: SQLFetch, SQLBindCol
- Found by: reviewer, while reviewing the SQLFetch/SQLBindCol interval conversion path
- Observed: `SQLFetch`/`SQLBindCol` bound-column interval conversion uses the
  default leading precision 2 and seconds precision 6 and ignores the ARD
  `SQL_DESC_DATETIME_INTERVAL_PRECISION`/`SQL_DESC_PRECISION` overrides. The
  `SQLGetData` `SQL_ARD_TYPE`/`SQL_C_DEFAULT` path honors those fields.
- Expected: the ARD `SQL_DESC_DATETIME_INTERVAL_PRECISION` and
  `SQL_DESC_PRECISION` overrides govern the interval leading and seconds
  precision for bound-column fetch conversion, as they do for `SQLGetData`
  (`docs/test-specs/phase-2/sql-get-data-c-data-types.md` D1).
- Needed: read the ARD overrides in the bound-column conversion path and add
  host-local tests; no capture or replay change.
- Task: bound-column-ard-precision-overrides
- PR: #955
