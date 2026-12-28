---
id: DEF-2026-12-06-sqlcopydesc-does-not-run-the-data-ptr-co
kind: def
state: resolved
status_text: resolved for SQLCopyDesc (capture deviation)
title: SQLCopyDesc does not run the DATA_PTR consistency check (`HY021`)
date: 2026-12-06
track: odbc
order: 297
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLCopyDesc
- Found by: task-tester, while capturing `SQLCopyDesc` (Phase 5)
- Observed: the reference runs a target descriptor consistency check when
  `SQL_DESC_DATA_PTR` is copied and returns `HY021` on a mismatch. No probe
  reproduced it: an APD-to-IPD copy of a bound parameter returns `SQL_SUCCESS`
  and copies the type fields, and an IPD `SQL_DESC_DATA_PTR` read is `HY091`.
  The host has no consistency-check model (`SQLSetDescField` has the same open
  item above).
- Update (2026-12-08): the shared helper contract is defined in
  `docs/test-specs/phase-5/sql-set-desc-field.md` (type and octet-length
  validation on the ARD, APD, explicit application descriptor, or IPD; no IRD
  check). `Descriptor::check_data_ptr_record` landed for `SQLSetDescField`.
- Captured (2026-12-08): `copy_desc_apd_to_ipd_data_ptr_inconsistent` copies an
  APD record (`SQL_C_SLONG` -16, `OCTET_LENGTH` 4, `DATA_PTR` set) into an IPD.
  The APD write is individually consistent, so the source state materializes;
  SQLSRV32 returns `SQL_SUCCESS` and leaves the IPD with `CONCISE_TYPE`/`TYPE`
  -16 and `OCTET_LENGTH` 4. The reference requires `HY021`. The clean positive
  `copy_desc_apd_to_ipd_data_ptr_consistent` (`SQL_C_BIT`/`SQL_BIT` -7,
  `OCTET_LENGTH` 1) returns `SQL_SUCCESS` in the capture.
- Expected (follow the reference): `SQLCopyDesc` runs the shared check on the
  target record when the copied record carries `SQL_DESC_DATA_PTR`; a mismatch
  is `SQL_ERROR`/`HY021` with the call aborted and diagnostics on the target.
  The target IRD `HY016` and source IRD `HY007` gates precede it, and
  `SQL_DESC_ALLOC_TYPE` is still not copied. Spec:
  `docs/test-specs/phase-5/sql-copy-desc.md` conflict 7.
- Fixture state: `copy_desc_apd_to_ipd_data_ptr_inconsistent` is an explicit
  `PENDING_REPLAY` entry with this deviation reason, and the consistent
  scenario stays golden. `SQLSetDescRec` runs the shared check on its incoming
  type and length; `SQLCopyDesc` runs it on each copied record that presents
  `SQL_DESC_DATA_PTR` (`2-sql-copy-desc-usable-binding`).
