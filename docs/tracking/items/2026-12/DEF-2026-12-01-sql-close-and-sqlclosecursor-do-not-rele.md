---
id: DEF-2026-12-01-sql-close-and-sqlclosecursor-do-not-rele
kind: def
state: resolved
status_text: resolved (2026-12-11, task `2-sql-close-cursor-release-sidecar`)
title: SQL_CLOSE and SQLCloseCursor do not release sidecar cursor state
date: 2026-12-01
track: odbc
order: 402
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLFreeStmt
- Found by: reviewer, while reviewing `SQLFreeStmt` (Phase 0)
- Observed: `SQLFreeStmt(SQL_CLOSE)` clears the host's buffered `Cursor` and
  sends nothing to the sidecar. `SQLCloseCursor` does the same (D19). A
  sidecar-side pending page or cursor survives until the next execute,
  `SQL_DROP`/`SQLFreeHandle`, or disconnect.
- Expected: the
  [SQLFreeStmt reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlfreestmt-function?view=sql-server-ver17)
  and the
  [SQLCloseCursor reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlclosecursor-function?view=sql-server-ver17)
  say the close discards pending results. The host is the only thing that
  advances the sidecar cursor, so the retained state is unreachable and bounded
  to one page today, but a real backend's server-side cursor or locks could
  outlive the close.
- Needed: revisit if a sidecar-side cursor holds a server resource that must be
  released eagerly. D19 keeps `SQLCloseCursor` host-local for now (wire
  neutrality), so this PR adds no close-cursor wire message; the retention is
  the deliberate decision recorded here.
- Resolved (2026-12-11, task `2-sql-close-cursor-release-sidecar`): the D17
  follow-up adds the additive `FreeCursorRequest` (envelope `free_cursor = 40`).
  Both `SQLCloseCursor` and `SQLFreeStmt(SQL_CLOSE)` send it only when a cursor
  is open, and the sidecar releases the active-cursor slot, pending fetch page,
  catalog cursor, and static snapshot while preserving prepared text, retained
  direct-execute text, and statement attributes.
