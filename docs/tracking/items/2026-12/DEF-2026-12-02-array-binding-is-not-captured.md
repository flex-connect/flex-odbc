---
id: DEF-2026-12-02-array-binding-is-not-captured
kind: def
state: resolved
status_text: resolved (reference-derived)
title: Array binding is not captured
date: 2026-12-02
track: odbc
order: 368
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLBindCol
- Found by: tester, while capturing `SQLBindCol` (Phase 2)
- Observed: the fixture covers column-wise, single-row binding only.
  The `SQLSetStmtAttr`/`SQLGetStmtAttr` exports exist but reject
  `SQL_ATTR_ROW_BIND_TYPE` above `SQL_BIND_BY_COLUMN`, `SQL_ATTR_ROW_ARRAY_SIZE`
  above 1, `SQL_ATTR_ROW_BIND_OFFSET_PTR`, and `SQL_ATTR_APP_ROW_DESC` with
  `HYC00`; the binding-offset rules, row-wise structs, and the `SQL*Desc*` field
  API do not exist.
- Expected: the
  [SQLBindCol reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlbindcol-function?view=sql-server-ver17)
  "Binding Offsets", "Binding Arrays", "Column-Wise Binding", and "Row-Wise
  Binding" sections; ADR 0003 sequencing step 3 assigns them to the
  `SQLSetStmtAttr`/descriptor work.
- Resolved (2026-12-07, task `5-row-wise-binding`): row-wise binding and bind
  offsets are reference-derived, not captured (the queue record mandates no SQL
  Server capture). `SQL_ATTR_ROW_BIND_TYPE` and `SQL_ATTR_ROW_BIND_OFFSET_PTR`
  store the ARD headers, and `SQLFetch` applies the offset to the data and
  indicator addresses in row-wise mode only.
- Resolved (2026-12-07, task `5-array-binding`): array binding is also
  reference-derived, not captured. `SQL_ATTR_ROW_ARRAY_SIZE` stores the ARD
  `SQL_DESC_ARRAY_SIZE` header, `SQL_ATTR_ROW_STATUS_PTR`/`SQL_ATTR_ROWS_FETCHED_PTR`
  store the IRD pointer headers, and `SQLFetch` consumes up to the array size,
  writes the status and rows-fetched buffers, and marks a partial rowset with
  `SQL_ROW_NOROW`. `SQLGetData` is `HY109` while a block rowset is positioned.
  Spec: `docs/test-specs/phase-5/sql-array-binding.md`.
- Needed: none.
