---
id: DEF-2026-12-02-malformed-typed-cells-have-no-transport
kind: def
state: resolved
status_text: resolved
title: Malformed typed cells have no transport-level test
date: 2026-12-02
track: odbc
order: 391
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLGetData
- Found by: reviewer, while reviewing the typed result-value wire foundation
- Observed: `value_from_cell` maps a type-mismatched or malformed `Value` to
  `SQL_ERROR`/`HY000`, but the mock cannot emit one, so no conformance test
  exercises the path end to end.
- Expected: PR 2's conversion tests (or a mock failure mode) assert the
  `HY000` path without failing the fetch that produced the row.
- Resolution: the mock's `exec-malformed-cell` mode replaces the first cell of
  a modeled query with a text value under an integer column.
  `test-harness/tests/statement_get_data.rs` asserts that the fetch still
  succeeds and that `SQLGetData` returns `SQL_ERROR`/`HY000`.
