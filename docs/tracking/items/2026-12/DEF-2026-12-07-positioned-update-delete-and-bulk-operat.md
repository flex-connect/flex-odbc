---
id: DEF-2026-12-07-positioned-update-delete-and-bulk-operat
kind: def
state: resolved
status_text: resolved in part (2026-12-12)
title: Positioned update/delete and bulk operations are out of v1
date: 2026-12-07
track: odbc
order: 264
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLFetchScroll, SQLExtendedFetch
- Found by: architect, while writing ADR 0010 (`9-scroll-fetch-adr`)
- Observed: `SQLSetPos`, `SQLBulkOperations`, and `SQL_ATTR_ROW_OPERATION_PTR`
  remain unsupported. A static cursor is read-only, so there is no positioned
  update, delete, refresh, or bulk fetch path.
- Expected: [SQLSetPos](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetpos-function?view=sql-server-ver17)
  and [SQLBulkOperations](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlbulkoperations-function?view=sql-server-ver17).
- Resolved in part (2026-12-12, task `9-sqlsetpos-positioned-updates`): ADR
  0010 decision 13 adds `SQL_POSITION`, `SQL_REFRESH`, `SQL_UPDATE`, and
  `SQL_DELETE` over a static snapshot, capability-gated on
  `supports_set_pos` and at `SQL_CONCUR_LOCK` for the write operations.
- Still open: the bulk operations below.
