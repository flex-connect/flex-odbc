---
id: DEF-2026-12-02-sqlcolattribute-in-the-prepared-state-is
kind: def
state: resolved
status_text: resolved
title: SQLColAttribute in the prepared state is deferred
date: 2026-12-02
track: odbc
order: 375
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLColAttribute
- Found by: coder, while implementing `SQLColAttribute` (Phase 1)
- Observed: the host reports descriptor fields only after a successful
  `SQLExecDirect`; `SQLPrepare`/`SQLExecute` do not exist yet, so a
  prepared-but-not-executed statement cannot report an attribute. The capture
  catalog has no prepared-state scenario.
- Expected: the
  [SQLColAttribute reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlcolattribute-function?view=sql-server-ver17)
  allows the prepared state; ADR 0003 sequencing step 4 assigns it to the
  `SQLPrepare`/`SQLExecute` PR.
- Resolved: `col_attribute_after_prepare` (Phase 0 `SQLPrepare` fixture)
  captures a prepared SELECT: `SQL_DESC_CONCISE_TYPE` 4, `SQL_DESC_NAME`
  `"name"`, and `SQL_DESC_COUNT` 2. The host installs the IRD from the prepare
  reply; `docs/test-specs/phase-0/sql-prepare.md` pins it. `SQLExecute` remains
  a separate PR.
