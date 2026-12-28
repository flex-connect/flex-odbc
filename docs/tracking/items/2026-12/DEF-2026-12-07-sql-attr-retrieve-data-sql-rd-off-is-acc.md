---
id: DEF-2026-12-07-sql-attr-retrieve-data-sql-rd-off-is-acc
kind: def
state: resolved
status_text: resolved
title: `SQL_ATTR_RETRIEVE_DATA = SQL_RD_OFF` is accepted but not honored
date: 2026-12-07
track: odbc
order: 265
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLFetchScroll, SQLExtendedFetch
- Found by: architect, while writing ADR 0010 (`9-scroll-fetch-adr`)
- Observed: `SQLSetStmtAttr` accepts and reads back `SQL_RD_OFF`, but
  `SQLFetch`/`SQLFetchScroll` still retrieve bound data. The reference lets an
  application position the cursor and inspect the row status without paying for
  data retrieval.
- Expected: [SQL_ATTR_RETRIEVE_DATA](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetstmtattr-function?view=sql-server-ver17).
- Resolved (2026-12-10, task `9-sql-retrieve-data-off`): `SQLFetch`,
  `SQLFetchScroll`, and `SQLExtendedFetch` now position the cursor and write
  the row status, rows-fetched, and `SQL_ATTR_ROW_NUMBER` outputs without
  writing bound-column buffers or posting per-row conversion diagnostics;
  `SQL_RD_ON` is unchanged. `SQLGetData` still reads the positioned row — the
  reference suppresses retrieval by the fetch entrypoints only and defines no
  error for a read on a `SQL_RD_OFF` row (reference-silent, host-defined; the
  earlier "suppress `SQLGetData` read state" note was a guess). Conformance
  coverage is in `statement_fetch.rs`, `statement_static_cursor.rs`,
  `statement_extended_fetch.rs`, and `statement_attributes.rs`; the spec is
  `docs/test-specs/phase-9/sql-fetch-scroll.md`.
