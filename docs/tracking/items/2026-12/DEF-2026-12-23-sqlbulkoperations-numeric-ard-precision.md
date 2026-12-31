---
id: DEF-2026-12-23-sqlbulkoperations-numeric-ard-precision
kind: def
state: resolved
status_text: resolved (2026-12-24, task bound-column-ard-precision-overrides, PR #955)
title: SQLBulkOperations bound-column `SQL_C_NUMERIC` input ignores the ARD precision and scale
date: 2026-12-23
track: odbc
order: 19
source: docs/deferred/archive/2026-12.md
updated: 2026-12-31
---

- Function: SQLBulkOperations
- Found by: reviewer, while reviewing the bound-column numeric conversion path
- Observed: `SQLBulkOperations` bound-column `SQL_C_NUMERIC` input uses the
  default source precision 38 and scale 0 instead of the ARD
  `SQL_DESC_PRECISION`/`SQL_DESC_SCALE`. `SQLSetPos` UPDATE reads the ARD.
- Expected: the ARD `SQL_DESC_PRECISION` and `SQL_DESC_SCALE` govern the
  `SQL_C_NUMERIC` source precision and scale for `SQLBulkOperations`
  bound-column input, matching `SQLSetPos` UPDATE.
- Needed: read the ARD precision and scale in the `SQLBulkOperations`
  bound-column path and add host-local tests; no capture or replay change.
- Task: bound-column-ard-precision-overrides
- PR: #955
