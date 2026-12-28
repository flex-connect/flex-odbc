---
id: DEF-2026-12-03-sample-backends-keep-a-prior-catalog-cur
kind: def
state: resolved
status_text: resolved
title: Sample backends keep a prior catalog cursor across prepare/non-query execute
date: 2026-12-03
track: odbc
order: 339
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLColumns
- Found by: reviewer, while reviewing `SQLColumns` (Phase 4)
- Observed: the mock clears its shared catalog cursor on execute/prepare, but the Rust,
  C#, and Java samples only clear the prepared query and insert a cursor for
  result-set executions. The host rejects a catalog call over an open cursor with
  `24000` and the close paths are host-local (D19), so the host never reaches this;
  a direct sidecar client could fetch stale catalog rows after a prepare or a
  non-query execute on the same statement.
- Expected: a new execute/prepare on a statement replaces its prior result; parity
  with the mock's shared catalog cursor.
- Resolution: the Rust, C#, and Java `CsvBackend`s now remove the statement's
  catalog cursor at the same points the mock does — on a successful `prepare`,
  `exec_direct`, and `execute` — so a non-query or empty execution no longer
  leaves stale catalog rows fetchable. Each sample has a unit test for the
  prepare, direct-execute, and prepared-execute paths.
