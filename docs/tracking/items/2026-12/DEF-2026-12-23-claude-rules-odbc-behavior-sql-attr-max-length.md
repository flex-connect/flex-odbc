---
id: DEF-2026-12-23-claude-rules-odbc-behavior-sql-attr-max-length
kind: def
state: resolved
status_text: resolved (2026-12-24, interactive apply)
title: `.claude/rules/odbc-behavior.md` still says `SQL_ATTR_MAX_LENGTH`/`SQL_ATTR_ASYNC_ENABLE` are sidecar-owned and async on is `HYC00`
date: 2026-12-23
track: docs
order: 14
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: docs
- Task: sql-attr-max-length + async execution (Phase 5 merged slice)
- Found by: task-reviewer, while reviewing `182d2cc9..9b5c3746`.
- Observed: the `SQLSetStmtAttr`/`SQLGetStmtAttr` bullet in
  `.claude/rules/odbc-behavior.md` says "The sidecar owns the forwarded policy:
  `SQL_ATTR_NOSCAN` stores off/on, async on is `HYC00`, `SQL_ATTR_AUTO_IPD`,
  `SQL_ATTR_METADATA_ID`, `SQL_ATTR_MAX_LENGTH`, `SQL_ATTR_SIMULATE_CURSOR`,
  and the parameter-array/bookmark-pointer group are `HYC00`". The
  `SQLSetConnectAttr`/`SQLGetConnectAttr` bullet still lists async enable under
  the sidecar-owned forwarded policy, and the `SQLGetInfo` bullet does not list
  `SQL_ASYNC_MODE` among the host-local values. The host now owns
  `SQL_ATTR_MAX_LENGTH` (statement scope; connection scope is `HY092`),
  `SQL_ATTR_ASYNC_ENABLE` at statement and connection scope, and
  `SQL_ASYNC_MODE` (`SQL_AM_STATEMENT` 2), and implements statement-level
  asynchronous execution with `SQLCompleteAsync`; the lane cannot write
  `.claude/`.
- Expected: the three bullets describe the host-owned attributes, the
  statement-level async polling design, and the host-local `SQL_ASYNC_MODE`.
- Needed: an operator edit to `.claude/rules/odbc-behavior.md`; the lane cannot
  write `.claude/`. Draft: `docs/agent-changes/sql-attr-max-length-behavior-rule.md`.
- Resolved (2026-12-24, interactive apply): the statement-attribute,
  connection-attribute, and `SQLGetInfo` bullets now describe host-owned
  `SQL_ATTR_MAX_LENGTH`, host-owned `SQL_ATTR_ASYNC_ENABLE` at both scopes,
  statement-level async execution with `SQLCompleteAsync`, and host-local
  `SQL_ASYNC_MODE = SQL_AM_STATEMENT` (2).
