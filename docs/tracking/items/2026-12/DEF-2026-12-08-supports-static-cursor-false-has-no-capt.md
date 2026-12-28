---
id: DEF-2026-12-08-supports-static-cursor-false-has-no-capt
kind: def
state: resolved
status_text: resolved
title: `supports_static_cursor = false` has no capture
date: 2026-12-08
track: odbc
order: 227
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLFetchScroll, SQLExtendedFetch
- Found by: tester, while capturing Phase 9 (`9-scroll-fetch-spec`)
- Observed: ADR 0010 decisions 1-2 make `SQL_ATTR_CURSOR_TYPE = static`
  substitute forward-only with `01S02` when the connected sidecar does not
  advertise `supports_static_cursor`, and make `SQL_ATTR_CURSOR_SCROLLABLE =
  SQL_SCROLLABLE`/`SQL_SENSITIVITY_INSENSITIVE` return `HYC00`. SQL Server
  always supports static cursors, so no capture can produce that environment.
- Expected: ADR 0010 decisions 1-2 and [SQLSetStmtAttr
  `01S02`](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetstmtattr-function?view=sql-server-ver17).
- Needed: none. Host-only conformance coverage landed with `SQLFetchScroll`
  in `test-harness/tests/statement_static_cursor.rs`: the capability-absent
  `01S02`/`HYC00` gating, the capability-gated `SQLGetInfo` values, and the
  effective forward-only `HY106` on a non-NEXT orientation. No capture was
  invented.
