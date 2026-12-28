---
id: DEF-2026-12-08-a-driver-side-sqldriverconnectw-error-le
kind: def
state: resolved
status_text: resolved (2026-12-20, driver-connect-negative-buffer-length)
title: A driver-side SQLDriverConnectW error leaves the DM DBC closed
date: 2026-12-08
track: cross-cutting
order: 213
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: cross-cutting
- Found by: architect, fixing `6-dm-wide-entrypoint-case` scenario 6.
- Observed: with a negative `BufferLength` the Driver Manager passes the call
  to the driver; the driver connects and then rejects the output buffer with
  `SQL_ERROR` and no diagnostic. The Driver Manager then reports `SQL_ERROR`
  and keeps the application's DBC in the not-connected state, so
  `SQLDisconnect` returns `SQL_ERROR`/`08003`, while
  `SQLFreeHandle(SQL_HANDLE_DBC)` tears the driver connection down.
- Expected: the DM's connection state is its own; the DM tier frees the DBC
  instead of disconnecting on this path.
- Needed: none for the host; the tier's teardown follows the DM's state.
- Resolved: task `driver-connect-negative-buffer-length`: `SQLDriverConnect`
  and `SQLDriverConnectW` treat any negative `BufferLength` as no output buffer
  (no text written, `StringLength2Ptr` still set, connection result returned),
  so the connection stays open and the Driver Manager's DBC remains connected;
  the shared output helpers keep rejecting a negative length for their other
  callers. The ABI tests, the SDK harness test, and the DM wide-entrypoint
  scenario pin the rule.
