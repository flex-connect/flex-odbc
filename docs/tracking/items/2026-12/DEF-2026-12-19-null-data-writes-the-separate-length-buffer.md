---
id: DEF-2026-12-19-null-data-writes-the-separate-length-buffer
kind: def
state: resolved
status_text: resolved (2026-12-19, null-data-separate-length-buffer)
title: NULL data writes `SQL_NULL_DATA` to the separate octet-length buffer
date: 2026-12-19
track: odbc
order: 46
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLFetch
- Found by: reviewer, while `2-sql-bind-col-indicator-only`.
- Observed: `write_bound_lengths` (`sdk/src/odbc/result_set.rs:2043`) writes
  `SQL_NULL_DATA` to the separate octet-length cell on NULL data; the unit test
  `separate_indicator_and_octet_length_buffers_both_report_null_data`
  (`sdk/src/odbc/result_set.rs:2654`) pins it.
- Expected: the SQLFetch reference says a NULL value leaves the separate
  length/octet-length buffer unmodified (only the indicator buffer receives
  `SQL_NULL_DATA`).
- Needed: leave the separate octet-length buffer unmodified on NULL data,
  update the pinned test, and add a test; separate fix PR per D4.
- Resolved: task `null-data-separate-length-buffer`: `write_bound_lengths`
  (`sdk/src/odbc/result_set.rs`) writes `SQL_NULL_DATA` only to the indicator
  cell on NULL data and leaves a separate octet-length cell unmodified (a shared
  cell still gets `SQL_NULL_DATA`); the unit tests
  `separate_indicator_and_octet_length_buffers_leave_the_length_cell_on_null_data`
  and `separate_octet_length_buffer_keeps_its_sentinel_on_null_data` and the
  harness test `bind_col_separate_indicator_and_octet_length` pin it.
