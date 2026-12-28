---
id: DEF-2026-12-02-a-zero-row-select-reports-a-row-count-of
kind: def
state: resolved
status_text: resolved
title: A zero-row SELECT reports a row count of 0, not -1
date: 2026-12-02
track: odbc
order: 372
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLRowCount
- Found by: tester, while capturing `SQLRowCount` (Phase 1)
- Observed: `row_count_for_select` (`select customer_id, name from customers
  order by customer_id`) and `row_count_after_non_query` (`set nocount on`)
  return `SQL_SUCCESS` with `rowCount` -1, but `row_count_empty_result_set`
  (`select customer_id from customers where 1 = 0`) returns `SQL_SUCCESS` with
  `rowCount` 0 through the SQL Server driver. The fixture now asserts all three
  values (see `docs/test-specs/phase-1/sql-row-count.md`).
- Expected: the
  [SQLRowCount reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlrowcount-function?view=sql-server-ver17)
  defines the count only for UPDATE/INSERT/DELETE and the bulk/positioned
  operations; for a SELECT the value is driver-defined. ADR 0003 section 6
  pins the host's interim non-empty SELECT path at -1.
- Decision (architect): follow the capture. The refined behavior is empty
  initial result page -> 0 (the host detects it at execute time from the first
  page), non-empty SELECT -> -1, successful non-query -> -1. ADR 0003 section 6
  and the roadmap are updated to match; `row_count_empty_result_set` pins 0.
