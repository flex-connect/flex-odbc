---
id: DEF-2026-12-07-static-cursors-do-not-detect-their-own-c
kind: def
state: resolved
status_text: resolved (2026-12-23, static-cursor-self-update-detection)
title: Static cursors do not detect their own changes
date: 2026-12-07
track: odbc
order: 266
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLFetchScroll, SQLExtendedFetch
- Found by: architect, while writing ADR 0010 (`9-scroll-fetch-adr`)
- Observed: a static cursor reports `SQL_ROW_SUCCESS`/`SUCCESS_WITH_INFO`/
  `ERROR`/`NOROW` only; `SQL_ROW_UPDATED`, `SQL_ROW_DELETED`, and
  `SQL_ROW_ADDED` are never set because positioned updates are unsupported.
  `SQL_CA2_SENSITIVITY_ADDITIONS`/`DELETIONS`/`UPDATES` are `0`.
- Expected: [ODBC Static
  Cursors](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/odbc-static-cursors?view=sql-server-ver17).
- Needed: revisit with positioned updates.
- Resolved (2026-12-23, static-cursor-self-update-detection): the static cursor tracks its own `SQLSetPos`/`SQLBulkOperations` UPDATE, DELETE, and REFRESH changes and fetches report `SQL_ROW_UPDATED`/`SQL_ROW_DELETED` (DELETE overrides UPDATE; REFRESH clears UPDATE but never a deleted row); `SQL_CA2_SENSITIVITY_UPDATES`/`SQL_CA2_SENSITIVITY_DELETIONS` and `SQL_STATIC_SENSITIVITY` advertise the sensitivity, while additions remain unsupported (`SQL_ROW_ADDED` is never set).
