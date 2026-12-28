---
id: DEF-2026-12-07-sql-diag-cursor-row-count-and-the-crc-bi
kind: def
state: resolved
status_text: resolved
title: `SQL_DIAG_CURSOR_ROW_COUNT` and the CRC bits are not implemented
date: 2026-12-07
track: odbc
order: 271
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLFetchScroll, SQLExtendedFetch
- Found by: architect, while writing ADR 0010 (`9-scroll-fetch-adr`)
- Observed: a static snapshot knows its exact row count (`row_count`), but
  `SQL_DIAG_CURSOR_ROW_COUNT` is not exposed and `SQL_CA2_CRC_EXACT` is not
  set. `SQL_CA2_CRC_APPROXIMATE` is also `0`.
- Expected: [SQLGetInfo
  SQL_CA2_CRC_EXACT](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetinfo-function?view=sql-server-ver17)
  and [SQLGetDiagField](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdiagfield-function?view=sql-server-ver17).
- Resolved (2026-12-11, task `9-sql-diag-cursor-row-count`): `SQLGetDiagField`/
  `SQLGetDiagFieldW` answer the `SQL_DIAG_CURSOR_ROW_COUNT` header field from the
  open static cursor's effective count (clamped by `SQL_ATTR_MAX_ROWS`), with
  the captured driver-defined `-1` for a forward-only cursor, before execute,
  and after close; `SQL_STATIC_CURSOR_ATTRIBUTES2` sets `SQL_CA2_CRC_EXACT`
  when the sidecar advertises a static cursor. Conformance coverage is in
  `statement_diag_cursor_row_count.rs`; the spec is
  `docs/test-specs/phase-9/sql-fetch-scroll.md`.
