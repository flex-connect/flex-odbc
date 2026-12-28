---
id: DEF-2026-12-15-sqlsrv32-rejects-the-sql-type-date-sql-t
kind: def
state: resolved
status_text: resolved (2026-12-23, task sql-bind-parameter-deferred-closeout)
title: SQLSRV32 rejects the SQL_TYPE_DATE/SQL_TYPE_TIME parameter targets with HYC00
date: 2026-12-15
track: odbc
order: 95
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLBindParameter
- Found by: tester, while capturing `SQLBindParameter`+`SQLExecute` bound
  values (task `3-sql-bind-parameter-execute-capture`)
- Observed: `SQLBindParameter` with `SQL_C_TYPE_DATE` to `SQL_TYPE_DATE` (91)
  and `SQL_C_TYPE_TIME` to `SQL_TYPE_TIME` (92) returns `SQL_ERROR`/`HYC00`
  ("Optional feature not implemented") from `SQLSRV32.DLL` 10.00.26100. The
  ODBC 2.x concise spellings `SQL_DATE` (9) and `SQL_TIME` (10) are rejected
  the same way. `SQL_C_TYPE_DATE` to `SQL_TYPE_TIMESTAMP` (93) binds and
  executes (`bind_parameter_execute_date_to_timestamp`, Alice's date-cast row).
- Expected: the
  [SQLBindParameter reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlbindparameter-function?view=sql-server-ver17)
  lists `HYC00` for a valid ODBC SQL type identifier the data source does not
  support, which is what `SQLSRV32` reports here, so the failure is the data
  source's limitation, not a host expectation. The host's
  C-to-SQL matrix implements both pairs and returns `SQL_SUCCESS`, and
  `docs/test-specs/phase-3/sql-bind-parameter.md` records both as host-local
  SDK expectations.
- Resolution: none needed in the host. The two scenarios
  (`bind_parameter_execute_date`, `bind_parameter_execute_time`) stop at the
  failed bind and are `PENDING_REPLAY` because the host succeeds where the
  capture errors; the paired `SQL_TYPE_TIMESTAMP` capture covers the temporal
  execute path.
- Remaining gap: no SQL Server capture exists for a successful bind/execute of
  the `SQL_TYPE_DATE`/`SQL_TYPE_TIME` parameter targets; the legacy capture
  driver cannot produce one.
- Status: resolved, documented capture limitation.
- Resolved (2026-12-23, sql-bind-parameter-deferred-closeout): closed as a
  documented capture limitation with no host change. The host implements both
  date/time pairs; `bind_parameter_execute_date` and
  `bind_parameter_execute_time` remain `PENDING_REPLAY` for the SQLSRV32
  `HYC00` capture, and `docs/test-specs/phase-3/sql-bind-parameter.md` records
  the limitation.
