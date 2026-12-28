---
id: DEF-2026-12-08-claude-rules-odbc-behavior-md-stays-stal
kind: def
state: resolved
status_text: resolved (2026-12-09 closeout)
title: `.claude/rules/odbc-behavior.md` stays stale after `SQLExtendedFetch`
date: 2026-12-08
track: odbc
order: 228
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLFetchScroll, SQLExtendedFetch
- Found by: coder, while implementing `9-sql-extended-fetch` (Phase 9)
- Observed: the rules file still reports 39 supported ids / 55 exported symbols.
  After this change `SQLExtendedFetch` is exported, `SQL_API_SQLEXTENDEDFETCH`
  (59) is supported (41 ids, 57 supported exported symbols, 88 exports), and
  the 2.x entrypoint alias/rowset rules are in `docs/odbc-support.md`.
- Expected: the `.claude/rules/odbc-behavior.md` `SQLGetFunctions` bullet and a
  `SQLExtendedFetch` bullet.
- Needed: a rules-file update. `.claude/` is guarded from agent writes
  (`CLAUDE.md`), so this is recorded here for a human edit.
