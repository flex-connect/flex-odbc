---
id: DEF-2026-12-01-operationresponse-cannot-represent-sql-n
kind: def
state: resolved
status_text: resolved (wire shape)
title: OperationResponse cannot represent SQL_NO_DATA or success-with-info
date: 2026-12-01
track: odbc
order: 395
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLExecDirect
- Found by: coder, while implementing `SQLExecDirect` (Phase 0)
- Observed: `OperationResponse` carries `success`, one SQLSTATE, and optional
  `Result`/`Page` payloads. A zero-row searched DML (reference `SQL_NO_DATA`) or
  a successful call with an informational SQLSTATE (`SQL_SUCCESS_WITH_INFO`,
  for example `01S02`) has no wire representation; `handle_operation` maps every
  `success = false` reply to `SQL_ERROR`.
- Expected: the [SQLExecDirect reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlexecdirect-function?view=sql-server-ver17)
  lists `SQL_SUCCESS_WITH_INFO` and `SQL_NO_DATA` among its return values; the
  capture catalog has no such scenario yet.
- Needed: extend the response shape (a status enum or an explicit return code)
  before `SQLExecute`, `SQLRowCount`, or searched-DML scenarios replay; settle
  the mapping with the architect.
- Resolution (task `0-sql-exec-direct-status`): `OperationResponse` carries
  `OperationStatus status = 8` (`UNSPECIFIED`/`SUCCESS`/`SUCCESS_WITH_INFO`/
  `NO_DATA`/`ERROR`), with `success` retained as the protocol-v1 fallback. The
  host maps the status in `handle_operation`, installs a `SUCCESS_WITH_INFO`
  payload like `SUCCESS`, and returns `SQL_NO_DATA` without a diagnostic for
  `NO_DATA`. The spec is `docs/test-specs/phase-0/sql-exec-direct.md`. Task
  `1-sql-row-count-searched-dml` added `OperationResponse.affected_rows`
  (field 9) and the `SQLRowCount` caching for searched DML, so the counts no
  longer wait on this item.
