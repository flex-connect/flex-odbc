---
id: DEF-2026-12-02-sqldescribecol-in-the-prepared-state-is
kind: def
state: resolved
status_text: resolved
title: SQLDescribeCol in the prepared state is deferred
date: 2026-12-02
track: odbc
order: 382
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLDescribeCol
- Found by: coder, while implementing `SQLDescribeCol` (Phase 1)
- Observed: the host reports descriptor values only after a successful
  `SQLExecDirect`; `SQLPrepare`/`SQLExecute` do not exist yet, so a
  prepared-but-not-executed statement cannot be described. The capture catalog
  has no prepared-state scenario.
- Expected: the
  [SQLDescribeCol reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqldescribecol-function?view=sql-server-ver17)
  allows the prepared state; ADR 0003 sequencing step 4 assigns it to the
  `SQLPrepare`/`SQLExecute` PR.
- Resolved: `describe_col_after_prepare` (Phase 0 `SQLPrepare` fixture)
  captures column 2 of a prepared SELECT (`name`, `SQL_WVARCHAR`, size 64, not
  nullable). The host installs the IRD from the prepare reply;
  `docs/test-specs/phase-0/sql-prepare.md` pins it.
