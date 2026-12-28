---
id: DEF-2026-12-02-null-numericattributeptr-and-a-negative
kind: def
state: resolved
status_text: resolved
title: Null NumericAttributePtr and a negative BufferLength are not captured below the Driver Manager
date: 2026-12-02
track: odbc
order: 376
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLColAttribute
- Found by: coder, while implementing `SQLColAttribute` (Phase 1)
- Observed: the reference defines no behavior for a null
  `NumericAttributePtr`; the Windows Driver Manager screens a negative
  `BufferLength` as `HY090` before the driver sees it. Neither path was in the
  capture catalog, so replay could not pin them. The host guards the numeric
  output pointer, rejects a negative `BufferLength` with `HY090` for direct-FFI
  callers, and supports every reference field (no `HYC00` path).
- Expected: application errors, not portable driver behavior; the direct-FFI
  contract is covered by `test-harness/tests/statement_col_attribute.rs`.
- Resolved (task `2-sql-null-pointer-capture`): `col_attribute_negative_buffer_length`
  captures the Driver Manager's `SQL_ERROR`/`HY090`, and
  `col_attribute_null_numeric_output` captures `SQL_SUCCESS` for the
  reference-undefined null pointer. Both are `flex` / `dm`, reference-only, and
  never replay; the specs record the captures. The exercise also exposed an
  ANSI-only deviation: `SQLColAttribute` rejected a negative `BufferLength` on a
  numeric field, which the reference ignores. The ANSI branch now matches the
  wide form (reject only for a character field), pinned by
  `test-harness/tests/statement_col_attribute.rs` and
  `sdk/abi-tests/tests/statement.rs`. The character-field `HY090` path is
  unchanged.
