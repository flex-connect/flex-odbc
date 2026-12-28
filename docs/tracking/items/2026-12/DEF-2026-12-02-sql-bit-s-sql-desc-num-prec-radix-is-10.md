---
id: DEF-2026-12-02-sql-bit-s-sql-desc-num-prec-radix-is-10
kind: def
state: resolved
status_text: resolved
title: SQL_BIT's SQL_DESC_NUM_PREC_RADIX is 10 in the capture
date: 2026-12-02
track: odbc
order: 374
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLColAttribute
- Found by: tester, while capturing `SQLColAttribute` (Phase 1)
- Observed: `col_attribute_core_bit` records `SQL_DESC_NUM_PREC_RADIX` 10,
  `SQL_DESC_PRECISION` 1, and `SQL_DESC_UNSIGNED` 1 for `active BIT`.
- Expected: the reference defines 10 for exact numeric, 2 for approximate
  numeric, and 0 for non-numeric. SQL_BIT is described as "single bit binary
  data", but the column-size appendix groups it with the numeric types and gives
  it precision 1; SQL Server therefore treats it as exact numeric.
- Needed: confirm the reading before implementation. The fixture matches 10; if
  BIT is read as non-numeric, the value becomes 0 and the BIT step and outcome
  row must change.
- Decision (architect): follow the capture — SQL_BIT is treated as exact numeric
  (`SQL_DESC_NUM_PREC_RADIX` 10, precision 1, unsigned 1).
