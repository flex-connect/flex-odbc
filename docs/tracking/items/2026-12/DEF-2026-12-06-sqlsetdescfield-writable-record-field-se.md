---
id: DEF-2026-12-06-sqlsetdescfield-writable-record-field-se
kind: def
state: resolved
status_text: resolved (2026-12-09)
title: SQLSetDescField writable record field set
date: 2026-12-06
track: odbc
order: 294
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLSetDescField
- Found by: task-coder, while implementing `SQLSetDescField` (Phase 5)
- Observed: only `SQL_DESC_CONCISE_TYPE`/`TYPE`, `OCTET_LENGTH`, the
  data/indicator/octet-length pointers, IPD `SQL_DESC_NAME`, and the header
  fields are writable. Other reference R/W record fields (`SQL_DESC_PRECISION`,
  `SQL_DESC_SCALE`, `SQL_DESC_NUM_PREC_RADIX`, `SQL_DESC_LENGTH`,
  `SQL_DESC_DATETIME_INTERVAL_CODE`, and the IPD-only
  `SQL_DESC_PARAMETER_TYPE`/`SQL_DESC_UNNAMED`) return `HY091`.
  `SQL_DESC_NULLABLE` is **not** in this set: the reference marks it IRD: R,
  IPD: R and says an application cannot set it, so it stays read-only.
- Fixture added: the `feat/sql-set-desc-field-field-set` branch captures 10
  scenarios for the writable set, its `HY016`/`HY091`/`HY092`/`HY105`
  rejections, and the SQLSRV32 deviations. Spec:
  `docs/test-specs/phase-5/sql-set-desc-field.md`.
- Deferred: `SQL_DESC_DATETIME_INTERVAL_PRECISION` is removed from this set.
  Its numeric identifier is 26, the same as the `SQL_DESC_ROWS_PROCESSED_PTR`
  header. The host treats 26 as that header everywhere and this slice leaves the
  header rules unchanged; the ARD/APD/explicit-descriptor record field would
  require a kind-aware header rule, and the IPD is ambiguous because the
  reference marks both names R/W. No scenario captures it (spec conflict 18).
- Deviation: SQLSRV32 returns `SQL_ERROR`/`HY091` for
  `SQL_DESC_NUM_PREC_RADIX` on the ARD, APD, and IPD although the reference
  marks it R/W. The host follows the reference; the two capture scenarios
  become explicit `PENDING_REPLAY` entries (spec conflict 13).
- Resolved (task `5-sql-set-desc-field-field-set`, implementation commit
  `e129921`): the host stores and reads back PRECISION, SCALE, NUM_PREC_RADIX,
  LENGTH, and DATETIME_INTERVAL_CODE on explicit/ARD/APD/IPD records and
  PARAMETER_TYPE/UNNAMED on the IPD, with the documented GET widths. The six
  round-trip/rejection scenarios are golden; the two NUM_PREC_RADIX captures
  stay explicit `PENDING_REPLAY` entries because the capture is the deviation.
