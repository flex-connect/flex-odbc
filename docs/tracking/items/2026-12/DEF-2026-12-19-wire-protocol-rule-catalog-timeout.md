---
id: DEF-2026-12-19-wire-protocol-rule-catalog-timeout
kind: def
state: resolved
status_text: resolved (2026-12-20, docs/rules-sweep)
title: `.claude/rules/wire-protocol.md` still says `SQL_ATTR_CONNECTION_TIMEOUT` for catalog calls
date: 2026-12-19
track: docs
order: 51
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: docs
- Found by: reviewer, while `11-stmt-state-conformance` (divergence 11).
- Observed: `.claude/rules/wire-protocol.md` says
  "`SQL_ATTR_CONNECTION_TIMEOUT` for catalog and information calls"; catalog
  functions and `SQLDescribeParam` now use `SQL_ATTR_QUERY_TIMEOUT` (`HYT00`),
  while `SQLGetInfo` stays on `SQL_ATTR_CONNECTION_TIMEOUT`.
- Expected: the rule wording should say "information calls" only.
- Needed: an operator edit to `.claude/rules/wire-protocol.md`; the lane cannot
  write `.claude/`.
- Resolved: the dispatch bullet now assigns `SQL_ATTR_QUERY_TIMEOUT` to query
  operations, catalog functions, and `SQLDescribeParam`, and
  `SQL_ATTR_CONNECTION_TIMEOUT` to information calls (`SQLGetInfo`),
  connection attribute pass-through, and disconnect.
