---
id: DEF-2026-12-07-claude-rules-odbc-behavior-md-lacks-the
kind: def
state: resolved
status_text: resolved (2026-12-09 closeout)
title: `.claude/rules/odbc-behavior.md` lacks the `SQLEndTran` bullet
date: 2026-12-07
track: docs
order: 235
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: docs
- Found by: reviewer, while reviewing `5-sql-end-tran` (Phase 5)
- Observed: the spec's export/surface expectations ask for an `SQLEndTran`
  bullet in the path-scoped behavior rule; the queue brief forbids writes under
  `.claude/` (the harness guards it), so the behavior is recorded in
  `docs/test-specs/phase-5/sql-end-tran.md` and `docs/conformance-matrix.md`
  instead.
- Expected: the rule states the autocommit-only no-op contract (connected DBC
  `SQL_SUCCESS`, ENV always `SQL_SUCCESS`, unconnected or disconnected DBC
  `08003`, bad `CompletionType` `HY012`, bad `HandleType` `HY092`, null, freed,
  or mismatched token `SQL_INVALID_HANDLE`, cursor and prepared state preserved).
- Needed: an interactive session outside the queue.
