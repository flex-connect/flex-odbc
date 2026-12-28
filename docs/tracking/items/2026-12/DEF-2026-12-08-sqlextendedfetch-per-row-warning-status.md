---
id: DEF-2026-12-08-sqlextendedfetch-per-row-warning-status
kind: def
state: resolved
status_text: resolved
title: `SQLExtendedFetch` per-row warning status is host-only coverage
date: 2026-12-08
track: odbc
order: 226
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLFetchScroll, SQLExtendedFetch
- Found by: tester, while capturing Phase 9 (`9-scroll-fetch-spec`)
- Observed: SQLSRV32's row statuses for a per-row truncation warning are
  `[SQL_ROW_ERROR, SQL_ROW_SUCCESS]`, which is driver-defined. The reference
  requires `SQL_ROW_SUCCESS` (not `SQL_ROW_SUCCESS_WITH_INFO`) and `01S01` as
  the first record of the row's diagnostic group.
  `extended_fetch_row_warning_status_success` asserts only the return and
  SQLSTATE because no SQL Server capture can assert the reference rule.
- Expected: [SQLFetchScroll Error
  Handling](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlfetchscroll-function?view=sql-server-ver17).
- Needed: none. Host-only conformance coverage landed with `SQLExtendedFetch`
  in `test-harness/tests/statement_extended_fetch.rs`: a per-row truncation
  warning is `SQL_ROW_SUCCESS` with the `01S01`/`01004` group, and an all-error
  rowset is `SQL_SUCCESS_WITH_INFO` with `SQL_ROW_ERROR` statuses and one
  `01S01`/`22002` group per row. No capture was invented.
