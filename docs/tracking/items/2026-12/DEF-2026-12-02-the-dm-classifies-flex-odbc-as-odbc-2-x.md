---
id: DEF-2026-12-02-the-dm-classifies-flex-odbc-as-odbc-2-x
kind: def
state: resolved
status_text: resolved (pre-connect classification)
title: The DM classifies flex-odbc as ODBC 2.x and remaps date/time/timestamp C types
date: 2026-12-02
track: cross-cutting
order: 357
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: cross-cutting
- Found by: architect, while running the first DM-mediated end-to-end demo
- Observed: through the 64-bit Windows DM (manually registered driver/DSN, Rust
  sample sidecar), `SQLBindCol(stmt, 4, SQL_C_TYPE_TIMESTAMP, ...)` logs
  `SWORD 93 <SQL_C_TYPE_TIMESTAMP>` at the DM level, but the driver receives C
  type 11 and returns `HY003` ("Invalid application buffer type: C type 11").
  The DM therefore treats flex-odbc as an ODBC 2.x driver and maps the 3.x
  timestamp C type to the 2.x identifier. With `created_at` bound as
  `SQL_C_CHAR`, the rest of the flow (connect, execute, metadata,
  SLONG/WCHAR/CHAR/BIT/DOUBLE binds, fetch, `SQLGetData`, `SQLRowCount`,
  truncation, NULL, teardown) runs green.
- Expected: a 3.x driver exposes `SQLGetInfo(SQL_DRIVER_ODBC_VER)`, which the DM
  uses to decide ANSI/Unicode and 2.x/3.x mapping; without it the DM falls back
  to 2.x behavior.
- Observed after Phase 4's ANSI `SQLGetInfo` landed: the DM's internal probe is
  `SQLGetInfo(SQL_DRIVER_ODBC_VER, BufferLength 12)` on the
  **allocated-but-unconnected** DBC (`connected = false`). The host follows the
  reference's open-connection rule and returns `08003`, so the DM still
  classifies 2.x and answers the application's `SQLGetInfo(77)` with its cached
  `"02.00"`. The probe is not in the DM trace (a driver-side diagnostic print
  observed it). A scratch build that answered host-owned info pre-connect made
  the DM return `"03.52"` and clear the `SQLDriverConnect` warning, but the next
  `SQLExecDirect` faulted (see the item below).
- Needed: decide whether to answer driver-owned info types (at least
  `SQL_DRIVER_ODBC_VER`) before connect, which the reference forbids (`08003`
  except `SQL_ODBC_VER`) but the Windows DM requires for 3.x classification.
  That relaxation alone is not enough: the DM's 3.x path faults at
  `SQLExecDirect`, so it must land with the fix for the next item. The
  reference-faithful `08003` stays until then.
- Confirmed and pinned (2026-12-08, task `6-dm-3x-exec-direct-fault`): the
  opt-in DM run now binds `created_at` as `SQL_C_TYPE_TIMESTAMP` and checks the
  fetched `SQL_TIMESTAMP_STRUCT` against the `customer_types` baseline, so the
  C type reaching the driver as 93 (rather than the 2.x rewrite to 11) is
  asserted on every provisioned run
  (`docs/test-specs/phase-6/dm-3x-classification.md`). The pull request's
  `dm-tier` job is the confirming run. The first-run trace is
  `%TEMP%\flex-trace\SQL.LOG.timestamp-c-type-11`; the pre-connect probe trace
  is `%TEMP%\flex-trace\SQL.LOG.getinfo-relax`; the demo source is
  `%TEMP%\flex-trace\demo` on the developer machine (not checked in).
- Decision (user, 2026-12-02): **defer the DM 3.x classification path.** Keep
  the reference-faithful `08003` and the DM's 2.x behavior until the 3.x path
  below is understood and a broader 3.x surface exists. No driver change is
  made for it in the `SQLGetInfo` PR; revisit after Phase 4/5 surface work.
- Resolved (user, 2026-12-07): answer host-owned `SQLGetInfo` values on an
  allocated-but-never-connected DBC and keep `08003` after a later disconnect.
  This is the DM-required deviation from the reference's open-connection rule
  (PR #194); forwarded `SQL_DBMS_NAME`/`SQL_DBMS_VER` still require a
  connection. The DM tier now exercises the 3.x path; the `SQLExecDirect` fault
  in the next item was retested and pinned against the current wide/attribute
  surface (PR #258).
