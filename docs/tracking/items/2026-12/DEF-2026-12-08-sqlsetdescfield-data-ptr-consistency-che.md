---
id: DEF-2026-12-08-sqlsetdescfield-data-ptr-consistency-che
kind: def
state: resolved
status_text: resolved (2026-12-20, task `descriptor-clear-on-type-change`)
title: SQLSetDescField DATA_PTR consistency check (`HY021`)
date: 2026-12-08
track: odbc
order: 215
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLSetDescField
- Found by: task-coder, while implementing `SQLSetDescField` (Phase 5)
- Observed: the reference runs a descriptor consistency check when
  `SQL_DESC_DATA_PTR` is set on an APD, ARD, or IPD and returns `HY021` on an
  invalid type or inconsistent length; an IPD `DATA_PTR` only forces the check
  and is not stored, and an IRD never runs it. The host stored the pointer
  without a check.
- Captured (2026-12-08): SQLSRV32 accepts the mismatched writes with
  `SQL_SUCCESS` (`set_desc_field_data_ptr_inconsistent_length` on an explicit
  descriptor and `set_desc_field_ipd_data_ptr_inconsistent` on the IPD); an
  IPD `DATA_PTR` read is `HY091`, and an IRD `DATA_PTR` write is `HY016`.
  SQLSRV32 rejects an invalid `CONCISE_TYPE` 9999 with `HY021` at the type
  write itself, so the type-validity half of the `DATA_PTR` rule is
  uncapturable.
- Expected (follow the reference): the host returns `HY021` for a type/length
  mismatch, accepts an IPD `DATA_PTR` without storing it, and returns `HY016`
  for an IRD write. The two captured mismatch scenarios are explicit
  `PENDING_REPLAY` entries (the capture is the documented deviation); the IPD
  not-stored scenario is now golden. The type and negative-length rules are
  pinned by the host-only ABI test
  `set_desc_field_data_ptr_check_through_the_dll` and a shared-helper unit
  test. Spec: `docs/test-specs/phase-5/sql-set-desc-field.md`.
- Resolved (2026-12-08): `Descriptor::check_data_ptr_record` runs from the
  shared descriptor set path for `SQLSetDescField` and `SQLSetDescFieldW`
  pointer writes; the explicit mismatch capture moved to `PENDING_REPLAY`, the
  IPD not-stored capture is golden, and an ARD fixed-size binding derives its
  declared length from the C type size rather than the ignored
  `BufferLength`.
- Resolved for `SQLSetDescRec` (2026-12-08): the shared validation core
  (`check_data_ptr_index` + `check_data_ptr_values`) runs on every
  `SQLSetDescRec` call with the incoming `Type`/`Length`; a passing IPD write
  does not store `DATA_PTR`, and record 0/negative records stay `07009` with
  the IRD `HY016` first.
- Resolved for `SQLCopyDesc` (2026-12-11,
  `2-sql-copy-desc-usable-binding`): the copy runs the same
  `check_data_ptr_record` helper on each copied record that presents
  `SQL_DESC_DATA_PTR`, after the target IRD `HY016` and source IRD `HY007`
  gates.
- Resolved for the consistency bullets (2026-12-12): the shared value core
  implements the datetime/interval code, numeric precision/scale, and seconds
  precision rules for the record path and `SQLSetDescRec`, in the reference's
  listed order after the type and octet-length rules. The fourth bullet
  (interval leading precision) stays unenforceable: identifier 26 is the
  `SQL_DESC_ROWS_PROCESSED_PTR` header (conflict 18), no record stores a leading
  precision, and `SQLSetDescRec` has no such argument. Only that bullet is
  deferred.
- Deferred (2026-12-15, task `9-bookmark-descriptor-record`): the reference's
  "Sequence of Setting Descriptor Fields" rule that setting `SQL_DESC_TYPE` or
  a type attribute after `SQL_DESC_DATA_PTR` clears `SQL_DESC_DATA_PTR` and
  unbinds the record is not implemented. It is generic descriptor-wide
  behavior, applies to every ARD record (not only the bookmark record 0), and
  is unchanged by the bookmark descriptor-record slice. The bookmark record's
  own shape, gating, and unbind rule are implemented; the generic
  clear-on-type-change rule is a separate follow-up.
- Resolved (2026-12-20, task `descriptor-clear-on-type-change`): the shared
  descriptor set path (`Descriptor::set_field`) now clears the effective
  `SQL_DESC_DATA_PTR` after a successful write of a type or type-attribute
  record field (`SQL_DESC_TYPE`, `SQL_DESC_CONCISE_TYPE`,
  `SQL_DESC_DATETIME_INTERVAL_CODE`, `SQL_DESC_OCTET_LENGTH`,
  `SQL_DESC_PRECISION`, `SQL_DESC_SCALE`, `SQL_DESC_LENGTH`,
  `SQL_DESC_NUM_PREC_RADIX`) on every writable ARD/APD/IPD/explicit record,
  including bookmark record 0; the IPD is a no-op because it never stores
  `SQL_DESC_DATA_PTR`. Spec: `docs/test-specs/phase-5/sql-set-desc-field.md`
  ("Host rule: clear-on-type-change"); tests:
  `sdk/src/odbc/descriptor/mod.rs::set_field_type_change_clears_data_ptr`,
  `set_field_type_change_clears_bookmark_data_ptr`, and
  `sdk/abi-tests/tests/statement_descriptor.rs::set_desc_field_clear_on_type_change_through_the_dll`.
