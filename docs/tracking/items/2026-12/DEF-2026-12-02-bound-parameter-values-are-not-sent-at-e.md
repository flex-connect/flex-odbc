---
id: DEF-2026-12-02-bound-parameter-values-are-not-sent-at-e
kind: def
state: resolved
status_text: resolved
title: Bound parameter values are not sent at execute
date: 2026-12-02
track: odbc
order: 361
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLBindParameter
- Found by: architect, while completing the Phase 3 host-local slice
- Observed: `SQLBindParameter` stores the APD binding and `SQLExecute`/`SQLExecDirect`
  do not read it; the wire protocol carries no parameter values and the samples
  do not parse `?` markers. A statement whose SQL contains markers still executes
  as text.
- Expected: the [SQLBindParameter
  reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlbindparameter-function?view=sql-server-ver17)
  requires the driver to send bound values (or data-at-execution) at execution
  time.
- Decision (architect, ADR 0004): `ExecDirectRequest` and `ExecuteRequest` carry
  `repeated Parameter { number, sql_type, value }` with a typed `Cell`; the host
  snapshots the APD at execution and converts each C value to the bound SQL
  type, and the mock substitutes each marker with the value's SQL literal.
- Needed: none for the host and mock. Sample substitution and the remaining
  conversion pairs are tracked below.
