---
id: DEF-2026-12-01-sqlfetch-sqlgetdata-conflate-never-execu
kind: def
state: resolved
status_text: resolved
title: SQLFetch/SQLGetData conflate never-executed and executed-without-result
date: 2026-12-01
track: cross-cutting
order: 404
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: cross-cutting
- Found by: reviewer, while reviewing `SQLFetch` and `SQLGetData` (Phase 2)
- Observed: `sdk/src/odbc/ffi/statement.rs` returns `SQL_ERROR`/`HY010` for
  both `SQLFetch` and `SQLGetData` whenever the statement has no cursor. The
  captured `fetch_before_exec_direct` proves the never-executed case; there is
  no capture for a statement that executed successfully but produced no result
  set.
- Expected: the ODBC references return `24000` (invalid cursor state) when the
  statement is in an executed state but has no result set, and `HY010` when the
  statement was never executed.
- Resolved (2026-12-10, task `2-sql-fetch-executed-no-result`): the SQL Server
  capture of `SQLExecDirect("set nocount on")` followed by `SQLFetch` or
  `SQLGetData` is `SQL_ERROR`/`24000`, matching the reference. Both functions
  now read the statement's executed state (tracked independently of the result
  set) and return `24000` for executed-without-result while keeping `HY010`
  for never-executed and prepared-not-executed statements. Scenarios
  `fetch_executed_no_result` and `get_data_executed_no_result` replay green;
  specs `docs/test-specs/phase-2/sql-fetch.md` and
  `docs/test-specs/phase-2/sql-get-data.md`.
- Residual: `.claude/rules/odbc-behavior.md` still describes the `SQLFetch`
  and `SQLGetData` no-result cases as `HY010`, and its `SQLFreeStmt` bullet
  does not say that `SQL_CLOSE` with no cursor open has no effect (so an
  executed non-query stays `24000`). The sensitive-file guard denies writes
  under `.claude/`; update those three bullets when such writes are permitted.
  No code change.

- Typed and NULL cells: the fixture CSV format has no quoting and no NULL
  representation; comparison is textual with numeric/boolean normalization.
- Fetch is pull/unary: the host sends a fetch request only from `SQLFetch` or
  `SQLFetchScroll` when the buffered `Page` reports `has_more`, with no server
  streaming or prefetch.
