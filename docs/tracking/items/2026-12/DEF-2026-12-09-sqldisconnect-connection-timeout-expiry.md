---
id: DEF-2026-12-09-sqldisconnect-connection-timeout-expiry
kind: def
state: resolved
status_text: resolved
title: `SQLDisconnect` connection-timeout expiry posts `08S01`, not the reference's `HYT01`
date: 2026-12-09
track: cross-cutting
order: 193
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: cross-cutting
- Found by: architect, while landing `arch-f1-teardown-deadline` (Phase 7,
  architecture finding F1)
- Observed: `SQLDisconnect` keeps DBC `SQL_ATTR_CONNECTION_TIMEOUT` (0 = no
  deadline), but an expired deadline takes the transport-failure path:
  `sdk/src/odbc/ffi/connection.rs` records `08S01` and calls
  `env.shutdown()` only when the transport did not apply its own fate. The
  `SQLDisconnect` reference lists `HYT01` ("The connection timeout period
  expired before the data source responded to the request, and the connection
  is still active").
- Expected: `HYT01` on the DBC for a connection-timeout expiry, per the
  reference's SQLSTATE table. `docs/test-specs/phase-7/teardown-deadline.md`
  deliberately pins today's `08S01` so a change stays visible.
- Needed: a separate change with its own test update; it alters a user-visible
  SQLSTATE and is outside F1's deadline-source fix.
- Resolution: `SQLDisconnect` now posts `HYT01` on an `IpcError::Timeout` and
  leaves the connection active — the DBC stays connected and its statements and
  explicit descriptors survive so the application can retry. `08S01` remains
  for a genuine link failure and `HY000` for a server-reported failure. The
  Phase 7 teardown-deadline fixture pins the rule
  (`test-harness/tests/teardown_deadline.rs`,
  `docs/test-specs/phase-7/teardown-deadline.md`).
