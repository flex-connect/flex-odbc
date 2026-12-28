---
id: DEF-2026-12-02-the-dm-uses-unicode-entrypoints-internal
kind: def
state: resolved
status_text: resolved
title: The DM uses Unicode entrypoints internally
date: 2026-12-02
track: cross-cutting
order: 360
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: cross-cutting
- Found by: architect, while running the first DM-mediated end-to-end demo
- Observed: the demo calls the ANSI exports, but the DM trace records
  `SQLDriverConnectW` and `SQLGetDiagRecW`; the DM thunked to the driver's ANSI
  exports and the flow succeeded. A Unicode application will need the wide
  `SQL...W` entrypoints and their `SQLWCHAR` semantics directly.
- Expected: the DM's ANSI/Unicode thunking is lossy and version-dependent;
  Phase 5 implements the wide entrypoints.
- Needed: add at least one wide-entrypoint application case to the DM tier once
  Phase 5 lands; no driver change in this slice.
- Resolved (task `6-dm-wide-entrypoint-case`): the DM tier now drives
  `SQLDriverConnectW` and `SQLColAttributeW` through `odbc32.dll` and asserts
  the SQLWCHAR argument, truncation, and diagnostic semantics; no driver
  change.
