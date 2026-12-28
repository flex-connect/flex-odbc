---
id: DEF-2026-12-02-disconnect-with-live-desc-can-crash-a-fu
kind: def
state: resolved
status_text: resolved
title: `disconnect_with_live_desc` can crash a full function capture
date: 2026-12-02
track: odbc
order: 378
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLGetDescField, SQLSetDescField, SQLGetDescRec, SQLSetDescRec, SQLCopyDesc
- Found by: tester, while capturing `SQLDescribeCol` (Phase 1)
- Observed: `dotnet run --project tools\sqlserver-baseline -c Release --
  functions --no-load` aborted with `0xC0000005` inside
  `SQLFreeHandle(SQL_HANDLE_DESC, ...)` for the pre-existing
  `disconnect_with_live_desc` scenario. The scenario allocated a descriptor,
  called `SQLDisconnect` (which the reference says frees explicitly allocated
  descriptors), then freed the now-stale descriptor handle; the Driver Manager
  usually returned `SQL_INVALID_HANDLE` (the old checked-in capture) but
  sometimes called into the driver and faulted. The crash reproduced with the
  catalog as it stood before the `SQLDescribeCol` fixture commit, so it was not
  caused by the new scenarios.
- Expected: the
  [SQLDisconnect reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqldisconnect-function?view=sql-server-ver17)
  states that disconnect frees explicitly allocated descriptors; using a freed
  handle afterwards is undefined application behavior, so a defined SQLSTATE
  cannot be relied on.
- Resolution: the scenario now captures only the defined behavior — allocate a
  descriptor, `SQLDisconnect` succeeds with it live — and no longer frees the
  dropped handle. `ScenarioContext.Disconnect` forgets its tracked descriptor so
  `Cleanup` does not free the dropped handle either. The host's own
  post-disconnect invalidation remains pinned by the direct-FFI descriptor
  conformance test (`test-harness/tests/descriptor_handles.rs`) and the
  reference. Two canonical full 116-scenario captures now complete without a
  crash and are byte-identical.
