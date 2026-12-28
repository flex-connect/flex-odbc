---
id: DEF-2026-12-08-claude-rules-odbc-behavior-md-sqlgetdata
kind: def
state: resolved
status_text: resolved (2026-12-09 closeout)
title: `.claude/rules/odbc-behavior.md` SQLGetData bullet omits 22002
date: 2026-12-08
track: odbc
order: 214
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLGetData
- Found by: reviewer, while reviewing the SQLGetData argument-validation slice
- Observed: the `SQLGetData` bullet says "A NULL cell sets `SQL_NULL_DATA` and
  returns `SQL_SUCCESS`" and does not mention the null-indicator exception.
- Expected: append that a null `StrLen_or_IndPtr` on NULL data is
  `SQL_ERROR`/`22002` before the column is consumed, matching the reference and
  the host behavior.
- Needed: the task harness guards `.claude/`; update the rules bullet in a
  change permitted to write there.
