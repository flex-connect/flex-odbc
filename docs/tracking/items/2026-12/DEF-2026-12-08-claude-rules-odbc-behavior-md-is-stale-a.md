---
id: DEF-2026-12-08-claude-rules-odbc-behavior-md-is-stale-a
kind: def
state: resolved
status_text: resolved (2026-12-09 closeout)
title: `.claude/rules/odbc-behavior.md` is stale after `SQLFetchScroll`
date: 2026-12-08
track: odbc
order: 229
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLFetchScroll, SQLExtendedFetch
- Found by: reviewer, while reviewing `9-sql-fetch-scroll` (Phase 9)
- Observed: the rule file still says the statement attributes substitute a
  scrollable/sensitive cursor and reject the remaining cursor settings with
  `HYC00`, and still reports 39 supported ids / 55 exported symbols / sixteen
  wide entrypoints. After this change `SQLFetchScroll` is exported,
  `SQL_API_SQLFETCHSCROLL` (1021) is supported (40 ids, 56 supported exported
  symbols), the cursor attributes and their gating follow ADR 0010 decisions
  1-2, and `SQLGetInfo` reports the ADR 0010 section 8 cursor values.
- Expected: `.claude/rules/odbc-behavior.md`'s `SQLSetStmtAttr`/`SQLGetStmtAttr`
  and `SQLGetInfo`/`SQLGetFunctions` bullets.
- Needed: a rules-file update. `.claude/` is guarded from agent writes
  (`CLAUDE.md`), so this is recorded here for a human edit.
