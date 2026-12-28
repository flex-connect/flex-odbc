---
id: DEF-2026-12-05-quoted-cursor-name-case-sensitivity-is-n
kind: def
state: resolved
status_text: resolved (2026-12-08)
title: Quoted cursor-name case sensitivity is not implemented
date: 2026-12-05
track: odbc
order: 318
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLSetCursorName
- Found by: reviewer, while reviewing `SQLSetCursorName` (Phase 5)
- Observed: `Statement::set_cursor_name` compares every duplicate with
  `eq_ignore_ascii_case`. The capture proves bare names are case-insensitive
  (`CursorCase` vs `cursorcase` -> `3C000`) but never exercises a quoted
  identifier. The reference's Comments say a cursor name that is a quoted
  identifier is treated case-sensitively, so `"Foo"` and `"foo"` should be
  distinct.
- Expected: [SQLSetCursorName Comments](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetcursorname-function?view=sql-server-ver17)
  — quoted-identifier case sensitivity, with the delimiter as the first
  character.
- Needed: capture the delimited-name behavior (or decide it from the
  reference) before implementing a quoted-name comparison; until then the
  captured bare-name semantics are the whole contract. The wide form shares
  the same `eq_ignore_ascii_case` comparison, so the gap applies to
  `SQLSetCursorNameW` too.
- Decision (2026-12-08): reference wins. The capture added five scenarios
  (`set_cursor_name_quoted_*`, `set_cursor_name_w_quoted_case_variant`) to
  `docs/test-specs/phase-5/sql-set-cursor-name.md`. SQLSRV32 accepts delimited
  names but compares `"Foo"` and `"foo"` as a `3C000` duplicate, contradicting
  the reference's quoted-identifier rule. The host follows the reference
  (quoted names compare case-sensitively; bare names stay ASCII
  case-insensitive), the two case-variant capture scenarios are a documented
  deviation moved to `PENDING_REPLAY` in the implementation, and the capture
  stays in the baseline unchanged. `"Foo"` vs bare `Foo` succeed (the capture
  is the oracle there because the reference is silent), and identical quoted
  names stay `3C000`. Resolved by the implementation on
  `feat/sql-set-cursor-name-quoted-case`.
