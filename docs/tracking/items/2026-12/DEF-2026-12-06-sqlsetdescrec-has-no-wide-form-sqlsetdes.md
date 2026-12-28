---
id: DEF-2026-12-06-sqlsetdescrec-has-no-wide-form-sqlsetdes
kind: def
state: resolved
status_text: resolved
title: `SQLSetDescRec` has no wide form; `SQLSetDescRecW` was a planner error
date: 2026-12-06
track: odbc
order: 299
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLSetDescRecW
- Found by: architect, while correcting the Phase 5 ledger
  (`5-docs-desc-rec-w-ledger`)
- Observed: the Phase 5 roadmap ledger listed `SQLSetDescRecW` as a remaining
  reference W-list function. The ODBC reference defines only
  [SQLSetDescRec](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetdescrec-function?view=sql-server-ver17);
  it has no character, name, or type-name arguments to widen. `odbc32.dll`
  exports no `SQLSetDescRecW`, while the `SQLGetDescRecW` control captured
  successfully in the same capture run.
- Expected: no wide form exists to implement, so no entrypoint is added.
- Decision (architect, 2026-12-06): `SQLSetDescRecW` is removed from the Phase 5
  ledger in `docs/roadmap.md`, and the queued task `5-sql-set-desc-rec-w` is
  dropped as a planner error. No flex-only alias export is added: the Driver
  Manager maps no `SQLSetDescRecW` and the reference defines none.
- Needed: nothing; the remaining reference W-list function is
  `SQLColumnPrivilegesW`.
