---
id: DEF-2026-12-07-sibling-catalog-tests-keep-unbounded-fet
kind: def
state: resolved
status_text: resolved
title: Sibling catalog tests keep unbounded fetch loops
date: 2026-12-07
track: cross-cutting
order: 261
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: cross-cutting
- Found by: coder, while implementing `5-fetch-loop-bounds` (F11)
- Observed: F11 listed four loops, which now cap at `MAX_FETCH_ROWS = 201`.
  Six more test files still loop on `SQLFetch` until `SQL_NO_DATA` with no cap:
  `test-harness/tests/statement_column_privileges.rs:89`,
  `statement_foreign_keys.rs:136`, `statement_procedure_columns.rs:111`,
  `statement_procedures.rs:83`, `statement_statistics.rs:108`, and
  `statement_table_privileges.rs:81`. They were added after F11 was written and
  are outside its listed scope.
- Expected: the same `MAX_FETCH_ROWS` bound and overflow panic as the four F11
  sites.
- Needed: a follow-up test-only PR.
- Status (2026-12-08): resolved by `5-catalog-fetch-bounds` (branch
  `feat/catalog-fetch-bounds`). All six files now cap at
  `MAX_FETCH_ROWS = 201` with the same overflow panic as the four F11 sites.
  Test-only; no driver behavior change.
