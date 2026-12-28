---
id: DEF-2026-12-17-sqlbindcol-cannot-keep-an-indicator-only
kind: def
state: resolved
status_text: resolved (2026-12-19, 2-sql-bind-col-indicator-only)
title: `SQLBindCol` cannot keep an indicator-only binding
date: 2026-12-17
track: cross-cutting
order: 61
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: cross-cutting
- Found by: reviewer, task `10-type-binding-conformance` (B4).
- Observed: the SQLBindCol reference says an application "can unbind the data
  buffer for a column but still have a length/indicator buffer bound for the
  column, if the *TargetValuePtr* argument in the call to **SQLBindCol** is a
  null pointer but the *StrLen_or_IndPtr* argument is a valid value." This host
  clears the whole record binding, including `SQL_DESC_INDICATOR_PTR` and
  `SQL_DESC_OCTET_LENGTH_PTR`, on a null-target `SQLBindCol`, so the next fetch
  writes neither the data buffer nor the indicator. The phase-2 test
  `test-harness/tests/statement_bind_col.rs` pins the indicator untouched after
  such an unbind.
- Needed: an indicator-only binding path (retain the length/indicator pointer,
  write the length or `SQL_NULL_DATA` with no data buffer) and a phase-2 test
  update. Outside this slice, which only releases the binding.
- Resolved: task `2-sql-bind-col-indicator-only`: `ColumnBinding` distinguishes
  an indicator-only binding (`target_value` zero with a non-zero
  indicator/octet-length pointer); `SQLBindCol` keeps the binding when
  `TargetValuePtr` is null and `StrLen_or_IndPtr` is non-null, and a full unbind
  requires both null; `SQLFetch` writes the converted length or `SQL_NULL_DATA`
  to the indicator with no data-buffer write and no `01004`; `SQL_DESC_COUNT`
  grows for indicator-only binds and trims trailing records on full unbind.
