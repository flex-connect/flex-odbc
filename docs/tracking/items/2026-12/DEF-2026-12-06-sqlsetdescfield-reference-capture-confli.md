---
id: DEF-2026-12-06-sqlsetdescfield-reference-capture-confli
kind: def
state: resolved
status_text: resolved (follow the reference)
title: SQLSetDescField reference/capture conflicts
date: 2026-12-06
track: odbc
order: 292
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLSetDescField
- Found by: task-tester, while capturing `SQLSetDescField` (Phase 5)
- Observed: three writes differ between the reference and SQLSRV32.
  (1) IPD `SQL_DESC_NAME`: the reference classifies it IPD R/W; SQLSRV32
  returns `SQL_ERROR`/`HY092` for every length, `SQL_NTS`, and state probed
  (`set_desc_field_ipd_name_character`), so no successful character-field
  `BufferLength` case can be captured. (2) IRD
  `SQL_DESC_ROWS_PROCESSED_PTR`: the reference classifies it IRD R/W and its
  `HY016` row excludes that field; SQLSRV32 returns `SQL_ERROR`/`HY016` at
  RecNumber 0 and 1 (`set_desc_field_rows_processed_ptr_ird`).
  (3) IPD `SQL_DESC_ROWS_PROCESSED_PTR` at RecNumber 0: SQLSRV32 returns
  `SQL_ERROR`/`07009` although the reference says `RecNumber` is ignored for
  header fields; record 1 is accepted and round-trips
  (`set_desc_field_rows_processed_ptr_ipd` uses record 1 and does not assert
  record 0).
- Expected: `docs/test-specs/phase-5/sql-set-desc-field.md` reference digest;
  ADR 0006 originally followed the capture for the descriptor API where the
  two differ.
- Decision (user, 2026-12-06): follow the ODBC 3.5 reference for all three
  conflicts. The SQL Server capture is a documented deviation and
  `test-data/expected/*` is unchanged. The host accepts and stores IPD
  `SQL_DESC_NAME` with the reference character `BufferLength` rules, accepts
  IRD `SQL_DESC_ROWS_PROCESSED_PTR`, and ignores `RecNumber` for header fields
  so IPD `SQL_DESC_ROWS_PROCESSED_PTR` at record 0 succeeds.
  `set_desc_field_ipd_name_character` and
  `set_desc_field_rows_processed_ptr_ird` are explicit `PENDING_REPLAY`
  entries whose reasons record the HY092 and HY016 captures;
  `set_desc_field_rows_processed_ptr_ipd` stays green and gets a host unit
  test for the record-0 rule. The fixture is frozen and coding proceeds.
