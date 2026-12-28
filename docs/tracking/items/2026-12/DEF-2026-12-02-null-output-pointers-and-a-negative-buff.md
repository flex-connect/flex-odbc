---
id: DEF-2026-12-02-null-output-pointers-and-a-negative-buff
kind: def
state: resolved
status_text: resolved
title: Null output pointers and a negative BufferLength are not captured below the Driver Manager
date: 2026-12-02
track: odbc
order: 384
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLDescribeCol
- Found by: coder, while implementing `SQLDescribeCol` (Phase 1)
- Observed: the reference defines no behavior for a null `NameLengthPtr`,
  `DataTypePtr`, `ColumnSizePtr`, `DecimalDigitsPtr`, or `NullablePtr`; the
  Windows Driver Manager screens a negative `BufferLength` as `HY090` before the
  driver sees it. Neither path was in the capture catalog, so replay could not
  pin them. The host guards every output pointer and rejects a negative
  `BufferLength` with `HY090` for direct-FFI callers.
- Expected: application errors, not portable driver behavior; the direct-FFI
  contract is covered by `test-harness/tests/statement_describe_col.rs`.
- Resolved (task `2-sql-null-pointer-capture`): `describe_col_negative_buffer_length`
  captures the Driver Manager's `SQL_ERROR`/`HY090`, and
  `describe_col_null_outputs` captures `SQL_SUCCESS` with each output pointer
  null in turn. Both are `flex` / `dm`, reference-only, and never replay; the
  specs record the captures and the unchanged direct-FFI contract. No behavior
  change.
