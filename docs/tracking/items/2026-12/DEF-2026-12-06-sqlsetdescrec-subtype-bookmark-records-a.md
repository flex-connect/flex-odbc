---
id: DEF-2026-12-06-sqlsetdescrec-subtype-bookmark-records-a
kind: def
state: resolved
status_text: resolved (2026-12-15, tasks 5-sql-set-desc-rec-subtype / 5-sql-set-desc-rec-consistency-followup / 9-bookmark-descriptor-record)
title: SQLSetDescRec SubType, bookmark records, and HY021 are uncaptured
date: 2026-12-06
track: odbc
order: 301
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLSetDescRec
- Found by: task-tester (capture) and task-reviewer (implicit ARD), while
  delivering `SQLSetDescRec` (Phase 5)
- Observed (2026-12-06): the fixture covered Type, Length, Precision, Scale,
  the three deferred pointers, count growth, and the captured error paths. It
  did not capture the `SQL_DESC_DATETIME_INTERVAL_CODE` write (`Type`
  SQL_DATETIME/SQL_INTERVAL with a datetime/interval SubType), an explicit
  descriptor RecNumber 0 (the ADR 0006 record model has no bookmark record),
  an implicit ARD RecNumber 0, or the `HY021` consistency-check failure. The
  reference's `07009` row lists RecNumber 0 for an implicitly allocated APD and
  for an IPD, and a negative record; it does not list an implicit ARD record 0
  (an ARD bookmark binds the bookmark column) and exempts an explicitly
  allocated application descriptor.
- Captured (2026-12-08, `docs/test-specs/phase-5/sql-set-desc-rec.md`):
  - `set_desc_rec_datetime_subtype_timestamp` - Type SQL_DATETIME + SubType
    SQL_CODE_TIMESTAMP reads TYPE 9, CONCISE_TYPE 93,
    DATETIME_INTERVAL_CODE 3, OCTET_LENGTH 16. The host stores the verbose
    code as the concise type and its `SQLGetDescField` for
    `SQL_DESC_DATETIME_INTERVAL_CODE` does not exist yet, so the entry is
    `PENDING_REPLAY`.
  - `set_desc_rec_interval_subtype` - Type SQL_INTERVAL + SubType SQL_CODE_YEAR
    reads TYPE 10, CONCISE_TYPE 101, DATETIME_INTERVAL_CODE 1, OCTET_LENGTH 4;
    the host has no interval model, so the entry is `PENDING_REPLAY`.
  - `set_desc_rec_implicit_ard_bookmark_rec_number` and
    `set_desc_rec_explicit_bookmark_rec_number` - SQLSRV32 returns
    `SQL_ERROR`/`07006` for record 0 with bookmarks off; the host returns
    `07009` and has no bookmark record, so both are `PENDING_REPLAY`.
  - `set_desc_rec_inconsistent_length`, `set_desc_rec_negative_length`, and
    `set_desc_rec_ipd_inconsistent_length` - SQLSRV32 accepts the writes with
    `SQL_SUCCESS`; the host follows the reference's consistency check and
    returns `HY021`, so all three are `PENDING_REPLAY` (see the 2026-12-08
    `HY021` entry above).
- Needed: a SubType/verbose datetime/interval record model (the
  `SQL_DESC_DATETIME_INTERVAL_CODE` read and write path, including the
  interval codes) and a bookmark-record model (record 0 on an implicit ARD
  and on an explicitly allocated application descriptor). The precision/scale
  and datetime/interval-code consistency bullets also remain deferred. Both
  models are later slices; no expectation changes here.
- Resolved for SubType (task `5-sql-set-desc-rec-subtype`, implementation
  commit `aaa28e3`): `SQLSetDescRec` stores `SubType` as
  `SQL_DESC_DATETIME_INTERVAL_CODE` when `Type` is `SQL_DATETIME` or
  `SQL_INTERVAL`, derives `SQL_DESC_CONCISE_TYPE` from the pair
  (date/time/timestamp 91/92/93, interval codes 1-13 to 101-113), and the
  record reads `SQL_DESC_TYPE` as `SQL_DATETIME` (9) or `SQL_INTERVAL` (10).
  `set_desc_rec_datetime_subtype_timestamp` and
  `set_desc_rec_interval_subtype` became golden; the two captures match the
  host. The bookmark-record model was still deferred at that point (closed
  below); the invalid datetime/interval-code `HY021` consistency bullet remains
  deferred.
- Resolved (task `5-sql-set-desc-rec-consistency-followup`, 2026-12-15): a
  non-datetime/non-interval `Type` now clears `SQL_DESC_DATETIME_INTERVAL_CODE`
  to 0 (and `SQLGetDescRec` `SubTypePtr` reads 0), per the SQLSetDescField
  `SQL_DESC_TYPE` rule, so a record previously written as `SQL_DATETIME` or
  `SQL_INTERVAL` no longer keeps a stale `SubType`. A later direct
  `SQL_DESC_DATETIME_INTERVAL_CODE` field write still wins. Proven by unit test
  `set_desc_rec_clears_datetime_interval_code_on_a_non_datetime_rewrite` and
  the extended ABI test `set_desc_rec_through_the_dll`.
- Resolved (task `5-sql-set-desc-rec-consistency-followup`, 2026-12-15): the
  fixed-size consistency check now uses the record's effective concise type on
  both the IPD SQL-type and the application C-type paths, so an IPD
  `SQL_DATETIME` with `SQL_CODE_TIMESTAMP` and `Length` 16 passes instead of
  being read as `SQL_DATE`. Interval concise types have no fixed size, so any
  non-negative length passes. Proven by unit test
  `set_desc_rec_ipd_verbose_datetime_fixed_length_uses_the_concise_type` and
  the extended ABI test `set_desc_rec_through_the_dll`.
- Resolved (task `9-bookmark-descriptor-record`, 2026-12-15): the bookmark
  descriptor record is implemented and the ADR 0010 section 10 deferral is
  closed. Column 0 is a virtual record exposed through `SQLDescribeCol(0)`,
  `SQLColAttribute(0)`, `SQLGetDescField`/`SQLGetDescRec` (IRD record 0 and ARD
  record 0), and `SQLSetDescField`/`SQLSetDescRec` (implicit or explicit
  application descriptor record 0). It never changes `SQL_DESC_COUNT` or
  `SQLNumResultCols`; the IRD record is read-only (`HY016` on write) and the
  ARD record 0 is the same binding as `SQLBindCol(0)`. Variable mode is an
  8-byte `SQL_BINARY`/`SQL_C_VARBOOKMARK`; fixed mode is a 4-byte
  `SQL_INTEGER`/`SQL_C_BOOKMARK` (`SQL_C_ULONG`). APD/IPD record 0 stay
  `07009`. The `set_desc_rec_implicit_ard_bookmark_rec_number` and
  `set_desc_rec_explicit_bookmark_rec_number` captures (SQLSRV32
  `SQL_ERROR`/`07006`) now deviate from the host's `SQL_SUCCESS` and remain
  explicit `PENDING_REPLAY` entries; the capture is never the host
  expectation. The frozen values and host-only tests are in
  `docs/test-specs/phase-9/sql-fetch-scroll.md`.
