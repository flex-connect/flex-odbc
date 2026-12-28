---
id: DEF-2026-12-20-claude-rules-odbc-behavior-streamed-kinds
kind: def
state: resolved
status_text: resolved (2026-12-20, docs/rules-sweep)
title: `.claude/rules/odbc-behavior.md` SQLBindParameter bullet still says the streamed kinds are `HYC00` at bind
date: 2026-12-20
track: docs
order: 35
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: docs
- Found by: reviewer, while `streamed-parameter-kinds`.
- Observed: the `SQLBindParameter` bullet in `.claude/rules/odbc-behavior.md` says
  "only the ODBC 3.8 streamed kinds (the Windows SDK values 8 and 16) are
  defined but unsupported (`HYC00`)"; the host now accepts both kinds at bind,
  enforces the execute-time `07007` rule for kind 8, and returns `HYC00` at
  execute for the unimplemented streaming slice.
- Expected: the rule should say the streamed kinds bind (`SQL_SUCCESS`), a
  kind-8 input bound buffer is `07007` at execute, and the unimplemented
  streaming slice is `HYC00` at execute before any request.
- Needed: an operator edit to `.claude/rules/odbc-behavior.md`; the lane cannot
  write `.claude/`. Draft: `docs/agent-changes/sqlbindparameter-streamed-kinds-rule.md`.
- Resolved: the `SQLBindParameter` bullet now says the ODBC 3.8 streamed kinds
  (the Windows SDK values 8 and 16) bind (`SQL_SUCCESS`), a kind-8 input bound
  buffer is `07007` at execute, and the unimplemented streaming slice is
  `HYC00` at execute before any request.
