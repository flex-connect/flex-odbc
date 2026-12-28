---
id: DEF-2026-12-03-sqldescribeparam-after-sqlexecdirect-is
kind: def
state: resolved
status_text: resolved
title: SQLDescribeParam after SQLExecDirect is HY010
date: 2026-12-03
track: odbc
order: 346
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLBindParameter
- Found by: architect, while wiring the sidecar-backed describe
- Observed: the host accepts `SQLDescribeParam` only after a successful
  `SQLPrepare`; a directly executed statement is `SQL_ERROR`/`HY010`. The
  statement does not retain the `SQLExecDirect` text, so the request could not
  name it.
- Expected: the [SQLDescribeParam
  reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqldescribeparam-function?view=sql-server-ver17)
  lists `HY010` for a call "before calling SQLPrepare or SQLExecDirect", so
  describing a directly executed statement is permitted.
- Resolution: a successful `SQLExecDirect` retains its original query text on
  the statement while the cursor is live, and `SQLDescribeParam` is permitted
  when the statement is prepared or has that retained text. Closing the cursor
  (`SQLCloseCursor`/`SQLFreeStmt(SQL_CLOSE)`), preparing, or a failed execute
  clears it, restoring `HY010`; prepared-statement behavior is unchanged. The
  mock and the three CSV samples retain the same text and clear it on statement
  free and disconnect. `statement_bind_parameter` covers the three direct
  execute scenarios.
