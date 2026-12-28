---
id: DEF-2026-12-11-claude-rules-odbc-behavior-md-sqlcolattr
kind: def
state: resolved
status_text: resolved (2026-12-20, docs/rules-sweep)
title: `.claude/rules/odbc-behavior.md` SQLColAttribute bullet predates the numeric-field rule
date: 2026-12-11
track: odbc
order: 138
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLColAttribute
- Found by: reviewer, while reviewing task `2-sql-null-pointer-capture`
- Observed: the rules bullet says "a negative `BufferLength` is `HY090`"
  without the character-field qualifier. After this task the ANSI form ignores
  `BufferLength` on a numeric field, matching the wide form and the reference;
  the spec records the same rule.
- Needed: a one-line rule update ("on a character field; numeric fields ignore
  it"). The `.claude/` tree is harness-guarded for agents, so the maintainer
  makes the edit; no code or spec change.
- Proposal (task `7-colattribute-bufferlength-rule`):
  `docs/agent-changes/colattribute-numeric-buffer-length.md` holds the exact
  verbatim before/after for the bullet's `HY090` sentence (currently lines
  268-269). Main-session apply step: replace those two lines with the
  proposal's "After" text and close this entry.
- Resolved: the `SQLColAttribute` bullet now says a negative `BufferLength` is
  `HY090` on a character field and is ignored on a numeric field.
