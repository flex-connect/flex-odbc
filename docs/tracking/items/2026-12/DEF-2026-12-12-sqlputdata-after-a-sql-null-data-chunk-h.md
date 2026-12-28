---
id: DEF-2026-12-12-sqlputdata-after-a-sql-null-data-chunk-h
kind: def
state: resolved
status_text: resolved (capture deviation; scenario stays PENDING_REPLAY)
title: SQLPutData after a SQL_NULL_DATA chunk: HY020 vs SQL_NEED_DATA
date: 2026-12-12
track: odbc
order: 125
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLParamData, SQLPutData
- Found by: tester, while writing the Phase 3 data-at-execution spec
- Observed: after a first `SQLPutData` with `SQL_NULL_DATA` for a character
  data-at-execution parameter, a second `SQLPutData` with data returns
  `SQL_NEED_DATA` on SQLSRV32 (`put_data_null_then_data`), not an error.
- Expected: the [SQLPutData
  reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlputdata-function?view=sql-server-ver17)
  is explicit: `HY020` is "**SQLPutData** was called more than once since the
  call that returned SQL_NEED_DATA, and in one of those calls, the
  *StrLen_or_Ind* argument contained SQL_NULL_DATA or SQL_DEFAULT_PARAM" — i.e.
  sending data after a NULL chunk is `HY020`. The reference decides, so the
  host must return `HY020`.
- Needed: none beyond following the reference. The scenario is
  `PENDING_REPLAY` because the captured oracle is `SQL_NEED_DATA`; the host
  returns `HY020` and the replay entry records the deviation
  (`docs/test-specs/phase-3/sql-param-data-put-data.md`).
- Resolution: closed 2026-12-15. The host returns `HY020` for data after a
  `SQL_NULL_DATA` chunk (`ConvertError::concatenate_null` in
  `sdk/src/odbc/convert/mod.rs`, reached from the `SQLPutData` handler in
  `sdk/src/odbc/ffi/statement.rs`). The captured `SQL_NEED_DATA` stays a
  permanent capture deviation: `put_data_null_then_data` remains
  `PENDING_REPLAY` in `docs/test-specs/phase-3/sql-param-data-put-data.md`.
