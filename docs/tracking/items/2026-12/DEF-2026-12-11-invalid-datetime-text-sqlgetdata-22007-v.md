---
id: DEF-2026-12-11-invalid-datetime-text-sqlgetdata-22007-v
kind: def
state: resolved
status_text: resolved (2026-12-23, task sql-get-data-deferred-closeout)
title: Invalid datetime text: SQLGetData 22007 vs SQL-to-C Character 22018
date: 2026-12-11
track: odbc
order: 149
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLGetData
- Found by: reviewer, while reviewing the remaining SQL-to-C targets (Phase 2)
- Observed: the SQLGetData SQLSTATE table's `22007` covers a character column
  returned to a date/time/timestamp structure with an invalid value; the SQL
  to C: Character appendix names `22018` for the same case. The spec and the
  host use `22007`.
- Expected: the two reference pages conflict; `22007` is the SQLGetData-specific
  answer and is kept.
- Needed: record the conflict in the spec's Conflicts / pending section; no
  behavior change unless the reference is clarified.
- Resolved (2026-12-23, sql-get-data-deferred-closeout): the conflict is
  recorded in the spec's Conflicts / pending section; the host keeps the
  SQLGetData-specific `22007` and no behavior change is made unless the
  reference is clarified.
