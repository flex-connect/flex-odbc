---
id: DEF-2026-12-12-sqlsetpos-on-an-unpositioned-forward-onl
kind: def
state: resolved
status_text: resolved (2026-12-23, task sql-fetch-scroll-deferred-closeout)
title: SQLSetPos on an unpositioned forward-only cursor reports HY109 before 24000
date: 2026-12-12
track: odbc
order: 128
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLFetchScroll, SQLExtendedFetch
- Found by: reviewer, while reviewing `9-sqlsetpos-positioned-updates`
- Observed: `sdk/src/odbc/ffi/statement.rs` checks the forward-only cursor type
  before the BeforeStart/AfterEnd `24000` check, so `SQLSetPos` on a
  forward-only cursor that has not yet fetched returns `HY109`. The phase-9
  spec step 3 and the `docs/conformance-matrix.md` row list `24000` first. The
  fixture `set_pos_forward_only_is_hy109` fetches one row first and pins
  `HY109` for the positioned case; a reverting hunk made that fixture return
  `24000`, so the frozen fixture rejected the reorder.
- Expected: [SQLSetPos
  SQLSTATEs](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetpos-function?view=sql-server-ver17).
  The reference permits both `HY109` and `24000` for this cursor state and does
  not order them.
- Decision (2026-12-12): keep `HY109` for an unpositioned forward-only cursor;
  both SQLSTATEs are reference-permitted and the fixture is frozen. Aligning
  the order would first require a forward-only `SQLFetch` to record
  `Cursor::position` so the fetched case still returns `HY109`; that is a
  separate cursor-state change. The docs sweep reconciles the spec and matrix
  wording.
- Residual: no code change. `docs/conformance-matrix.md` notes the observed
  precedence in the `SQLSetPos` row.
- Resolved (2026-12-23, sql-fetch-scroll-deferred-closeout): accepted as a
  permanent documented deviation; the host keeps `HY109` for an unpositioned
  forward-only cursor because the reference permits both `HY109` and `24000`
  and the frozen fixture pins `HY109`; `docs/developer/conformance-matrix.md`
  records the observed precedence.
