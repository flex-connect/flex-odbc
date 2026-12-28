---
id: DEF-2026-12-07-claude-rules-odbc-behavior-md-still-desc
kind: def
state: resolved
status_text: resolved (2026-12-09 closeout)
title: `.claude/rules/odbc-behavior.md` still describes 0 for SQL_ATTR_ROW_NUMBER
date: 2026-12-07
track: odbc
order: 257
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLSetStmtAttr, SQLGetStmtAttr, SQLSetConnectAttr, SQLGetConnectAttr
- Found by: reviewer, while landing `5-row-number-24000`
- Observed: the rule file says `SQL_ATTR_ROW_NUMBER` "reports the current row
  or 0 before a row is positioned"; the host now returns `SQL_ERROR`/`24000`
  when no cursor is open or the cursor is before the first row or past the end.
- Needed: replace that sentence with the positioned-row `SQL_SUCCESS` and
  `SQL_ERROR`/`24000` rule when writes under `.claude/` are permitted. The
  harness's sensitive-file guard denied the coder's and the architect's writes
  to `.claude/`. No code change.
