---
id: DEF-2026-12-02-server-side-prepare-validation-is-deferr
kind: def
state: resolved
status_text: resolved (2026-12-24, accepted sidecar-deferred behavior, PR #960)
title: Server-side prepare validation is deferred to SQLExecute
date: 2026-12-02
track: odbc
order: 352
source: docs/deferred/archive/2026-12.md
updated: 2026-12-31
---

- Function: SQLPrepare
- Found by: tester, while capturing `prepare_invalid_sql` and
  `execute_prepared_invalid_sql` (Phase 0)
- Observed: preparing `select * from missing_table` returns `SQL_SUCCESS`; the
  later `SQLExecute` returns `SQL_ERROR`/`42S02` with a second `42000`
  "Statement(s) could not be prepared." record. The reference notes that some
  drivers cannot return syntax/access errors at prepare and tells applications
  to handle them at `SQLNumResultCols`, `SQLDescribeCol`, `SQLColAttribute`, and
  `SQLExecute`.
- Expected: [SQLPrepare
  reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlprepare-function?view=sql-server-ver17),
  "Comments"; [SQLExecute
  reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlexecute-function?view=sql-server-ver17),
  "SQLExecute can return any SQLSTATE that can be returned by SQLPrepare".
- Needed: the `SQLPrepare` slice stores the query and must not fabricate a
  prepare-time validation error; the `SQLExecute` PR surfaces the sidecar's
  deferred error. `prepare_invalid_sql` and `execute_prepared_invalid_sql` stay
  capture-only/server.
- Task: sqlprepare-deferred-closeout
- PR: #960
- Resolved (2026-12-24, task `sqlprepare-deferred-closeout`): accepted
  sidecar-deferred behavior. `SQLPrepare` stores the query and installs the
  sidecar's result metadata with no host prepare-time validation; `SQLExecute`
  surfaces the sidecar's deferred `42S02`/`42000` error.
  `prepare_invalid_sql` and `execute_prepared_invalid_sql` stay
  capture-only/server, and no host test fabricates the error.
  `docs/test-specs/phase-0/sql-prepare.md` records the accepted behavior and
  its replay plan names the capture-only/server pair.
