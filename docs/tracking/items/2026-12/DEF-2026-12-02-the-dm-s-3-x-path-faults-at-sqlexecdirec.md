---
id: DEF-2026-12-02-the-dm-s-3-x-path-faults-at-sqlexecdirec
kind: def
state: resolved
status_text: resolved (retest pinned by the provisioned DM tier)
title: The DM's 3.x path faults at SQLExecDirect before the driver is entered
date: 2026-12-02
track: cross-cutting
order: 358
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: cross-cutting
- Found by: architect, while validating the SQLGetInfo DM classification
- Observed: a scratch release build that answered host-owned `SQLGetInfo` types
  before connect made the DM classify flex-odbc as ODBC 3.x (`"03.52"`, no
  `SQLDriverConnect` warning). The first `SQLExecDirect` then access-violated
  (`0xC0000005`) inside the demo process **before** the driver's
  `SQLExecDirect` was entered (the entry diagnostic never printed). The DM trace
  (`%TEMP%\flex-trace\SQL.LOG.getinfo-relax`) ends at `ENTER SQLExecDirect`
  with no `EXIT`. The untouched demo reproduces; tracing and driver-side prints
  located the fault in the DM/odbc32 boundary, and no native debugger was
  available to capture a stack.
- Expected: a 3.x-classified driver must satisfy the DM's 3.x statement path.
  The untested candidates are the statement-attribute exports (the ANSI
  `SQLGetStmtAttr`/`SQLSetStmtAttr` now exist; the wide `SQL...W` forms the DM
  may call internally do not), `SQLGetFunctions`, and the wide
  `SQL...W` entrypoints. The direct-ABI tiers never exercise `odbc32`.
- Needed (2026-12-02): capture a native stack (cdb or a WER local dump) and
  identify the missing entrypoint before relaxing the pre-connect check. Likely
  pairs with Phase 4 attributes/`SQLGetFunctions` and/or Phase 5 wide
  entrypoints; do not ship the pre-connect relaxation alone. Out of scope for
  the ANSI `SQLGetInfo` PR.
- Decision (user, 2026-12-02): **deferred.** Do not pursue the DM 3.x path in
  the current Phase 4 slices; keep this item open as the prerequisite for the
  DM tier. Revisit when the attribute/wide-entrypoint surface is wider, or when
  a debugger is available to identify the faulting entrypoint.
- Updated (2026-12-08, task `6-dm-3x-exec-direct-fault`, PR #258): retested on
  the current surface. Since the pre-connect `SQLGetInfo` answer landed (PR
  #194), every provisioned `dm-tier` run classifies flex-odbc as ODBC 3.x (the
  host now reports `"03.50"`; the capture's `"03.52"` is SQL Server's value)
  and drives ANSI `SQLExecDirect` and `SQLExecDirectW` through `odbc32.dll`;
  those merges passed, so the pre-driver access violation no longer reproduces.
  The retest is now pinned in the opt-in DM run: PR #258 pinned the `03` major
  version, and PR #266 tightened the assertion to the exact
  `SQLGetInfo(SQL_DRIVER_ODBC_VER)` text `"03.50"`; it also binds
  `SQL_C_TYPE_TIMESTAMP` (93) through the DM and then executes both statement
  entrypoints on that connection
  (`docs/test-specs/phase-6/dm-3x-classification.md`). The missing entrypoint
  cannot be named retroactively: no native stack was captured and the fault no
  longer reproduces, so the resolution is attributed to the widened
  attribute/`SQLGetFunctions`/wide-entrypoint surface, not to one export. The
  local session could not run the provisioned tier (medium integrity, so no
  HKLM driver key; no cdb/procdump; registry inspection blocked), so the pull
  request's `dm-tier` job was the confirming run. If a future run faults, reopen
  this item with its last `PASS` line and the `ENTER SQLExecDirect` trace
  boundary; a native stack is still needed to name the entrypoint.
- Needed: no driver or host change. The DM-required pre-connect
  host-owned `SQLGetInfo` answer (PR #194) remains the only deviation from the
  reference's open-connection rule; do not relax it further or widen the DM
  skip set to work around a fault.
