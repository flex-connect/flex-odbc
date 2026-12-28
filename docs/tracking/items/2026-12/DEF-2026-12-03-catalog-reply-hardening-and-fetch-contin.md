---
id: DEF-2026-12-03-catalog-reply-hardening-and-fetch-contin
kind: def
state: resolved
status_text: resolved
title: Catalog reply hardening and fetch-continuation coverage
date: 2026-12-03
track: odbc
order: 340
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLColumns
- Found by: reviewer, while reviewing `SQLColumns` (Phase 4)
- Observed: `SQLTables` and `SQLColumns` install a successful operation reply with
  `unwrap_or_default` for `Result`/`Page`, so a malformed success (no `Result`)
  becomes a zero-column cursor instead of `HY000`. The mock also returns fewer
  than `PAGE_SIZE` catalog rows, so the host's catalog `fetch` continuation is not
  exercised.
- Expected: the definition of done's malformed-reply mapping (`HY000`) and the
  shared `fetch` path.
- Covered: the mock's `columns-batches` mode returns more than `PAGE_SIZE`
  `SQLColumns` rows, and `statement_columns_fetches_more_than_one_page` asserts
  the total across two pages plus the host's `fetch` request. The malformed
  success reply (`HY000`) is still open.
- Needed: treat a successful catalog reply with no `Result` as `HY000` in both
  catalog functions.
- Resolved 2026-12-11 by `2-catalog-reply-hardening` (Phase 4): every
  sidecar-backed catalog handler (`get_tables`, `get_columns`,
  `get_primary_keys`, `get_foreign_keys`, `get_statistics`,
  `get_special_columns`, `get_procedures`, `get_procedure_columns`,
  `get_table_privileges`, and `get_column_privileges`) now maps a successful
  operation with no `Result` to `SQL_ERROR`/`HY000` without installing a
  cursor; a missing `Page` with a present `Result` stays an empty first page.
  The mock gains `tables-no-result`, `tables-no-result-with-info`,
  `columns-no-result`, `columns-no-result-with-info`, `tables-no-page`, and
  `columns-no-page`, and the SDK conformance tests cover both catalog
  functions' malformed, prepared, and empty-page cases.
