---
id: DEF-2026-12-12-bulk-operations-are-out-of-v1
kind: def
state: resolved
status_text: resolved (2026-12-23, bulk-operations)
title: Bulk operations are out of v1
date: 2026-12-12
track: odbc
order: 127
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLFetchScroll, SQLExtendedFetch
- Task: bulk-operations
- Found by: architect, while settling ADR 0010 decision 13
  (`9-sqlsetpos-positioned-updates`)
- Observed: `SQLBulkOperations`, `SQL_ADD`, `SQL_ATTR_ROW_OPERATION_PTR`, and
  the `SQLSetPos` `RowNumber = 0` multirow form stay unsupported. A multirow
  `SQLSetPos` is `HYC00` in this slice; single-row positioned operations land
  in decision 13.
- Expected: [SQLBulkOperations](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlbulkoperations-function?view=sql-server-ver17)
  and the `SQLSetPos` multirow rules in the
  [SQLSetPos reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetpos-function?view=sql-server-ver17).
- Needed: a row-operation-array design and a multirow wire shape; data-at-execution
  columns and optimistic concurrency stay deferred separately.
- Resolved (2026-12-23, bulk-operations): ADR 0040 and Phase 10 add the
  `SQLBulkOperations` export, the `SQLSetPos` multirow row-operation array and
  `SQL_ADD` alias, the host-owned `SQL_ATTR_ROW_OPERATION_PTR`, the additive
  `bulk` request/capability negotiation and `OperationResponse.bulk_rows`, the
  mock `bulk` mode, and Rust sample support. Data-at-execution columns stay a
  documented `HYC00` deviation
  (`DEF-2026-12-22-bulk-data-at-execution-need-data`) and optimistic
  concurrency stays deferred.
