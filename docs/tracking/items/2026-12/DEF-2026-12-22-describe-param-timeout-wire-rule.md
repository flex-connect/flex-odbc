---
id: DEF-2026-12-22-describe-param-timeout-wire-rule
kind: def
state: resolved
status_text: resolved (2026-12-24, interactive apply)
title: `.claude/rules/wire-protocol.md` still assigns `SQLDescribeParam` to `SQL_ATTR_QUERY_TIMEOUT`
date: 2026-12-22
track: docs
order: 25
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: docs
- Found by: architect, while `sql-describe-param-timeout-sqlstate`.
- Observed: the data-dispatch deadline bullet in `.claude/rules/wire-protocol.md`
  lists `SQL_ATTR_QUERY_TIMEOUT` for "query operations, catalog functions, and
  `SQLDescribeParam`". After resolving
  `DEF-2026-12-19-sql-describe-param-timeout-sqlstate`, `SQLDescribeParam` uses
  the DBC `SQL_ATTR_CONNECTION_TIMEOUT` (`HYT01`) per the reference page and
  ADR 0007; catalog functions keep `SQL_ATTR_QUERY_TIMEOUT` (`HYT00`). The lane
  cannot write `.claude/`.
- Expected: the bullet assigns `SQL_ATTR_QUERY_TIMEOUT` to query operations and
  catalog functions, and `SQL_ATTR_CONNECTION_TIMEOUT` to information calls
  (`SQLGetInfo`), `SQLDescribeParam`, connection attribute pass-through, and
  disconnect.
- Needed: an operator edit to `.claude/rules/wire-protocol.md`. Draft:
  `docs/agent-changes/describe-param-timeout-wire-rule.md`.
- Resolved (2026-12-24, interactive apply): the data-dispatch deadline bullet
  now assigns `SQL_ATTR_QUERY_TIMEOUT` to query operations and catalog
  functions, and `SQL_ATTR_CONNECTION_TIMEOUT` to information calls
  (`SQLGetInfo`), `SQLDescribeParam`, connection attribute pass-through, and
  disconnect.
