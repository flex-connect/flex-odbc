---
id: DEF-2026-12-07-per-row-diagnostic-ordering-beyond-01s01
kind: def
state: resolved
status_text: resolved (2026-12-23, per-row-diagnostic-ordering-beyond-01s01)
title: Per-row diagnostic ordering beyond `01S01` is bounded
date: 2026-12-07
track: odbc
order: 272
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLFetchScroll, SQLExtendedFetch
- Task: phase-10-part-6-diagnostics
- Found by: architect, while writing ADR 0010 (`9-scroll-fetch-adr`)
- Observed: within a row, diagnostics are ranked with the row's error record
  before `01S01` and `01S01` before warning detail; a warning-only row opens
  with `01S01`. The diagnostic sink retains at most 16 records, so a large
  rowset with many per-row warnings or errors cannot carry every detail
  record. The status array still reports every row. SQLSRV32's capture for
  `extended_fetch_all_rows_error` returns `01S01` first for each failed row;
  the host's rank insertion returns the row error `22002` first, so that
  scenario is an explicit `PENDING_REPLAY` capture deviation.
- Expected: [SQLFetchScroll Error
  Handling](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlfetchscroll-function?view=sql-server-ver17).
- Needed: raise or redesign the record cap if a real application needs every
  per-row detail; the within-row rank rule and the status array are the v1
  contract, while ordering across rows beyond that rule stays deferred. The
  `extended_fetch_all_rows_error` capture stays pending as a documented
  capture deviation.
- Resolved (2026-12-23, per-row-diagnostic-ordering-beyond-01s01): `DiagSink::insert_record` orders records by row number first (`SQL_ROW_NUMBER_UNKNOWN` -2, then `SQL_NO_ROW_NUMBER` -1/unset 0, then specific rows ascending by `SQL_DIAG_ROW_NUMBER`) and by rank (error, class 02, warning, stable) within a row, globally for fetch, parameter-array, bulk, and `SQLSetPos` records; fetch per-row records carry the 1-based rowset element in `SQL_DIAG_ROW_NUMBER` (including `01S01`; `SQL_DIAG_COLUMN_NUMBER` stays -1); and the fetch path raises the sink cap after the last clear to `min(rowset_size * (2 * bound_columns + 2), MAX_FETCH_RECORDS = 262_140)` clamped to at least 16, with `clear` resetting it to 16 and the newest-warning/oldest eviction rule unchanged. The extended-fetch scratch sink holds at least `2 * bound_columns + 1` records. `extended_fetch_all_rows_error` remains an explicit `PENDING_REPLAY` capture deviation (SQLSRV32 returns `01S01` first per failed row; flex returns `[22002, 01S01]` per row). The spec is `docs/test-specs/phase-9/sql-fetch-scroll.md` ("Per-row diagnostic ordering, row numbers, and the fetch record cap"); tests are unit tests in `sdk/src/odbc/diag.rs`/`fetch.rs`, SDK conformance tests in `test-harness/tests/statement_extended_fetch.rs` and `statement_parameter_arrays.rs`, and ABI tests in `sdk/abi-tests/tests/diagnostics.rs`.
