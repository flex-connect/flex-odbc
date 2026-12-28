---
id: DEF-2026-12-02-the-dm-screens-cursor-sequencing-before
kind: def
state: resolved
status_text: resolved
title: The DM screens cursor sequencing before the driver
date: 2026-12-02
track: cross-cutting
order: 359
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: cross-cutting
- Found by: architect, while running the first DM-mediated end-to-end demo
- Observed: after `SQLExecDirect` + `SQLFetch` left a cursor open, a second
  `SQLExecDirect` on the same statement returned `SQL_ERROR`/`24000` from the
  DM without reaching the driver. Calling `SQLCloseCursor` first succeeds. The
  direct-ABI tiers do not screen this, so they cannot catch it.
- Expected: the Driver Manager's per-handle function-sequence rules require the
  cursor to be closed before a new statement on the same handle; applications
  observe `24000`.
- Needed: encode the sequence in the DM-tier scenarios/spec (close the cursor
  before re-executing); no driver change. First-run trace:
  `%TEMP%\flex-trace\SQL.LOG.flow-with-24000`.
- Resolved (task `6-dm-cursor-sequencing`): the DM tier now runs the frozen
  sequence (execute, fetch one row, second execute -> `SQL_ERROR`/`24000`
  DM-screened, close cursor, re-execute) and prints
  `PASS  query (cursor sequencing)`; the direct-ABI `SQLExecDirect` replacement
  and the prepared `SQLExecute` `24000` are unchanged.
