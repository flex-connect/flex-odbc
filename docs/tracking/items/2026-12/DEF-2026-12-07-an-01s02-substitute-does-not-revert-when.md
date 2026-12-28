---
id: DEF-2026-12-07-an-01s02-substitute-does-not-revert-when
kind: def
state: resolved
status_text: resolved for the cursor attributes (2026-12-12, task `5-concurrency-substitution-order`)
title: An `01S02` substitute does not revert when the cursor closes
date: 2026-12-07
track: odbc
order: 270
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLFetchScroll, SQLExtendedFetch
- Found by: architect, while writing ADR 0010 (`9-scroll-fetch-adr`)
- Observed: the reference makes an `01S02` substitute valid only until the
  cursor closes, then reverts the statement attribute to its previous value.
  The current statement-attribute store keeps the substituted value
  permanently (for example, a substituted cursor type stays forward-only).
- Expected: [SQLSetStmtAttr
  `01S02`](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetstmtattr-function?view=sql-server-ver17).
- Needed: track the requested and effective values and restore the requested
  value on cursor close; the Phase 9 cursor attributes do this, and the
  existing attributes follow in a later fix.
- Resolution: the host-owned cursor attributes (`SQL_ATTR_CURSOR_TYPE` and
  `SQL_ATTR_CONCURRENCY`) track the requested value and restore it on
  `SQLCloseCursor`/`SQLFreeStmt(SQL_CLOSE)`; pinned by the concurrency
  substitution test and the existing cursor-type test. Attributes whose
  substitution the sidecar owns stay with the sidecar and are not restored by
  the host. Updated (2026-12-12, task `5-substitute-revert-on-close`):
  `SQL_ATTR_KEYSET_SIZE` moves from the forwarded set to the host-owned set for
  the same lifetime reason (the host observes its own cursor close), so its
  `01S02` substitute is restored on close; the wire messages and the
  substitution policy are unchanged.
