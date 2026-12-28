---
id: DEF-2026-12-16-claude-rules-odbc-behavior-md-diagnostic
kind: def
state: resolved
status_text: resolved (2026-12-20, docs/rules-sweep)
title: `.claude/rules/odbc-behavior.md` diagnostics bullet omits the phase-10 fields
date: 2026-12-16
track: docs
order: 68
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: docs
- Found by: reviewer, while reviewing phase-10 wire evolution.
- Observed: the diagnostics bullet lists only `NUMBER`, `RETURNCODE`, `SQLSTATE`,
  `NATIVE`, and `MESSAGE_TEXT`; the host also answers `SQL_DIAG_CLASS_ORIGIN`,
  `SQL_DIAG_COLUMN_NUMBER`, `SQL_DIAG_ROW_NUMBER`, and their `-1` sentinels
  (`SQL_NO_ROW_NUMBER`/`SQL_NO_COLUMN_NUMBER`).
- Expected: `docs/sidecar-guide.md` section 8 and
  `docs/test-specs/phase-10/wire-evolution.md` Part 3 define the added fields;
  the path-scoped rule is the normative summary and must agree.
- Needed: an operator with write access to `.claude/` applies the update; the
  lane cannot write `.claude/` (sensitive-path guard).
- Resolved: the diagnostics bullet now lists the header fields (`NUMBER`,
  `RETURNCODE`, `CURSOR_ROW_COUNT`, `ROW_COUNT`) and record fields (`SQLSTATE`,
  `NATIVE`, `MESSAGE_TEXT`, `SQL_DIAG_CLASS_ORIGIN`, `SQL_DIAG_ROW_NUMBER`,
  `SQL_DIAG_COLUMN_NUMBER` with the `-1` sentinels), plus the wide form and the
  class-origin derivation.
