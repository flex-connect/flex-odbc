---
id: DEF-2026-12-02-prepared-non-query-sqlrowcount-is-0-not
kind: def
state: resolved
status_text: resolved
title: Prepared non-query SQLRowCount is 0, not the direct path's -1
date: 2026-12-02
track: odbc
order: 354
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLExecute
- Found by: tester, while capturing `row_count_after_execute_non_query`
  (Phase 0 `SQLExecute`)
- Observed: prepare `set nocount on`, `SQLExecute`, then `SQLRowCount` returns
  `SQL_SUCCESS` with 0 (re-captured twice, stable). The direct-execute capture
  `row_count_after_non_query` (`SQLExecDirect` of the same SQL and
  `SQLRowCount`) returns `SQL_SUCCESS` with -1. The existing
  `row_count_after_execute` (-1) and
  `row_count_after_execute_empty_result` (0) otherwise match the direct
  captures.
- Expected: the [SQLRowCount
  reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlrowcount-function?view=sql-server-ver17)
  leaves the count driver-defined for non-DML statements; ADR 0003 section 6
  (and `CLAUDE.md`) pin the host's interim rule at 0 for an empty initial
  result page and -1 for a non-empty SELECT or a successful non-query.
- Decision (architect): follow each capture. A successful prepared non-query
  `SQLExecute` reports 0; the direct `SQLExecDirect` non-query keeps -1. The
  host sets 0 when `SQLExecute` succeeds with no page, and the direct path's
  rule is unchanged. `row_count_after_execute_non_query` pins 0; the host-only
  test asserts it. Do not change either capture.
- Needed: implement the `SQLExecute` no-page 0 rule and update the
  CLAUDE.md/ADR 0003 non-query wording to distinguish the direct (-1) and
  prepared (0) paths.
- Resolution: closed 2026-12-15. The `SQLExecute` no-page rule (`0`) is
  implemented, and ADR 0003 section 6 distinguishes the direct `SQLExecDirect`
  non-query (`-1`) from the prepared `SQLExecute` non-query (`0`); `CLAUDE.md`
  carries no row-count wording to update.
