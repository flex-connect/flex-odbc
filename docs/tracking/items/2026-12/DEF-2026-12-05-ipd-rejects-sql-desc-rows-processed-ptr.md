---
id: DEF-2026-12-05-ipd-rejects-sql-desc-rows-processed-ptr
kind: def
state: resolved
status_text: resolved (reference-first; capture is a deviation)
title: IPD rejects SQL_DESC_ROWS_PROCESSED_PTR and SET on IMP_* is HY017
date: 2026-12-05
track: odbc
order: 332
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLGetDescField
- Found by: task-tester, while capturing `SQLGetDescField` (Phase 5); corrected
  by task-reviewer
- Observed: SQLSRV32 returns `HY091` for `SQL_DESC_ROWS_PROCESSED_PTR` on the
  IPD and `HY017` for `SQLSetStmtAttr` on `SQL_ATTR_IMP_ROW_DESC` /
  `SQL_ATTR_IMP_PARAM_DESC`. ADR 0006 had expected a null pointer and
  `HY092`. The reference's field table classifies
  `SQL_DESC_ROWS_PROCESSED_PTR` as `SQLULEN *` with IRD/IPD R/W (default null)
  and ARD/APD Unused, so the captured IPD `HY091` is a capture/reference
  conflict, not a reference-consistent answer.
- Decision (architect): follow the capture for the IPD (the oracle); ADR 0006
  records the conflict. Superseded 2026-12-06: the reference decides, so the
  captured IPD `HY091` is a documented deviation, not the host expectation.
- Resolved 2026-12-06 by `7-spec-fix-desc-rows-processed-ipd`: the host reads
  `SQL_DESC_ROWS_PROCESSED_PTR` as a null pointer with `SQL_SUCCESS` on an
  unset IRD and IPD, and keeps the null-pointer success on the ARD, APD, and
  an explicit descriptor. `get_desc_field_header_defaults` and
  `get_desc_field_w_header_defaults` are explicit `PENDING_REPLAY` deviations;
  the baseline is unchanged. `HY017` for SET on the implicit descriptors is
  separate and stands.
- Needed: capture `SQL_DESC_ROWS_PROCESSED_PTR` on the IRD, ARD, APD, and an
  explicit descriptor. Only the IPD is captured; the IRD default is
  reference-derived and covered by a host unit test.
