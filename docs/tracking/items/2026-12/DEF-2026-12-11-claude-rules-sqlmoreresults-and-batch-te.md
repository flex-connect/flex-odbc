---
id: DEF-2026-12-11-claude-rules-sqlmoreresults-and-batch-te
kind: def
state: resolved
status_text: resolved (documentation follow-up)
title: `.claude/rules` SQLMoreResults and batch text is stale
date: 2026-12-11
track: odbc
order: 137
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLMoreResults
- Found by: reviewer, while reviewing the SQLMoreResults slice
- Observed: `.claude/rules/odbc-behavior.md` still reports 60 supported ids /
  88 exported symbols and has no `SQLMoreResults` or batch-`SQLRowCount`
  bullet; `.claude/rules/wire-protocol.md` does not list `more_results = 41` or
  the batch reply contract.
- Needed: update both files in a follow-up PR. The lane harness forbids writing
  under `.claude/`, so the SQLMoreResults task could not carry them. The
  current-facing docs (README, `DEVELOPMENT.md`, `BUILD.md`,
  `docs/conformance-matrix.md`, `docs/odbc-support.md`, `docs/roadmap.md`) are
  updated.
- Resolved 2026-12-11 by the round-2 documentation audit (D43–D44): both rules
  now list `more_results = 41` and its reply contract, the behavior rule has a
  `SQLMoreResults`/batch `SQLRowCount` bullet, and the counts are 61 supported
  ids and 89 exported symbols.
