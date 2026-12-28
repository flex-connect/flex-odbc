---
id: DEF-2026-12-02-a-freed-connection-handle-as-an-sql-hand
kind: def
state: resolved
status_text: resolved (2026-12-23, task sql-get-desc-field-deferred-closeout)
title: A freed connection handle as an SQL_HANDLE_DESC parent cannot be captured
date: 2026-12-02
track: odbc
order: 379
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLGetDescField, SQLSetDescField, SQLGetDescRec, SQLSetDescRec, SQLCopyDesc
- Found by: tester, while capturing `SQLAllocHandle(SQL_HANDLE_DESC, ...)`
  parent cases (Phase 1 descriptor foundation)
- Observed: `SQLAllocHandle(SQL_HANDLE_DESC, freed_dbc, ptr)` access-violates
  (`0xC0000005`) inside the Windows Driver Manager: the stale handle is
  dereferenced before the driver sees the call. The catalog therefore pins a
  valid environment handle and a null handle as the invalid-parent cases
  (`alloc_desc_from_env_parent`, `alloc_desc_from_null_parent`), both
  `SQL_INVALID_HANDLE`.
- Expected: the [SQLAllocHandle reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlallochandle-function?view=sql-server-ver17)
  requires a connection handle as `InputHandle` and states that an application
  must not use a handle after it is freed; the Driver Manager does not validate
  handles, so this is undefined behavior rather than a defined SQLSTATE.
- Needed: no driver behavior change. Keep the defined invalid-parent cases; if
  the freed-connection path matters later, exercise it below the Driver Manager
  (direct FFI) and pin the host's `SQL_INVALID_HANDLE` result.
- Resolved (2026-12-23, sql-get-desc-field-deferred-closeout): closed as a
  documented Driver Manager capture limitation with no host change. The
  Windows Driver Manager dereferences a freed `SQLHDBC` parent before the
  driver sees `SQLAllocHandle(SQL_HANDLE_DESC, ...)`, so the catalog keeps the
  valid-environment and null parent cases (`SQL_INVALID_HANDLE`). Direct FFI
  resolves the parent through `DbcCtx::resolve` in `alloc_handle_impl`, and a
  freed token is no longer in the handle registry, so it returns
  `SQL_INVALID_HANDLE` (a live but unconnected DBC remains
  `SQL_ERROR`/`08003`). No host, baseline, or capture change.
