---
id: DEF-2026-12-11-sqlrowcount-after-a-zero-row-intermediat
kind: def
state: resolved
status_text: resolved (deviation; scenario stays PENDING_REPLAY)
title: SQLRowCount after a zero-row intermediate searched DML returns SQL_SUCCESS/0, not SQL_NO_DATA
date: 2026-12-11
track: odbc
order: 135
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLMoreResults
- Found by: tester, while capturing `more_results_zero_row_searched_dml` (Phase 2)
- Observed: the batch `select ...; update customers set name = name where 1 = 0;
  select ...` captured through SQLSRV32. `SQLMoreResults` stepping onto the
  zero-row searched UPDATE returns `SQL_SUCCESS`, which matches the reference.
  A following `SQLRowCount` then returns `SQL_SUCCESS` with `rowCount` 0.
- Expected: the
  [SQLMoreResults reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlmoreresults-function?view=sql-server-ver17)
  says: "If an application calls **SQLRowCount** to retrieve the row count
  after a call to **SQLMoreResults** has not affected any rows, **SQLRowCount**
  will return SQL\_NO\_DATA."
- Needed: the host follows the reference (`SQLRowCount` is `SQL_NO_DATA` for
  that state); `more_results_zero_row_searched_dml` stays flex/portable but in
  `PENDING_REPLAY` with this reason and never asserts the captured
  `SQL_SUCCESS`/0 as the host expectation. Revisit only if the reference or a
  later driver changes.
- Resolution: closed 2026-12-15. `SQLMoreResults` marks a row-count-only
  result whose count is 0 as a zero-row searched DML
  (`Statement::mark_more_results_count` in `sdk/src/odbc/handles/statement.rs`),
  and `SQLRowCount` then returns the reference's `SQL_NO_DATA` with no
  diagnostic (`Statement::row_count_no_data` in the `SQLRowCount` adapter,
  `sdk/src/odbc/ffi/statement.rs`). The captured `SQL_SUCCESS`/0 stays a
  permanent capture deviation, so the scenario remains `PENDING_REPLAY` in
  `docs/test-specs/phase-2/sql-more-results.md`.
