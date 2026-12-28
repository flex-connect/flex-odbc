---
id: DEF-2026-12-11-sqlsrv32-continues-a-character-part-read
kind: def
state: resolved
status_text: resolved (2026-12-23, task sql-get-data-deferred-closeout)
title: SQLSRV32 continues a character part read across C targets
date: 2026-12-11
track: odbc
order: 141
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLGetData
- Found by: tester, while capturing the SQLGetData read state (Phase 2)
- Observed: `get_data_read_state_character_targets` reads `"Alice"` as
  `SQL_C_CHAR` in a 4-byte buffer (`"Al"`, indicator 8), then reads the same
  column as `SQL_C_WCHAR`; SQLSRV32 continues the part and returns `"ice"`
  (indicator 6). The host restarts the part read for a different target, so the
  second call returns the wide text from the beginning.
- Expected: [SQLGetData reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdata-function?view=sql-server-ver17),
  "Retrieving Data with SQLGetData", which keys the unread part by the call's
  `TargetType`; the host's per-(column, target) restart follows it.
- Needed: `PENDING_REPLAY` with the deviation reason; do not adopt the SQL
  Server continuation as the host expectation.
- Resolved (2026-12-23, sql-get-data-deferred-closeout): accepted as a permanent
  documented deviation; the host keys the read state by `(column, target type)`
  and restarts the part read for a different target per the reference, and the
  scenario stays `PENDING_REPLAY` with the deviation reason.
