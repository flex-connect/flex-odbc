---
id: DEF-2026-12-11-claude-rules-still-say-statement-attribu
kind: def
state: resolved
status_text: resolved
title: `.claude/rules` still say statement attributes are host-local
date: 2026-12-11
track: odbc
order: 150
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLSetStmtAttr, SQLGetStmtAttr, SQLSetConnectAttr, SQLGetConnectAttr
- Found by: architect, while landing the ADR 0012 statement-attribute sidecar
  pass-through (Phase 5)
- Observed: `.claude/rules/odbc-behavior.md`'s `SQLSetStmtAttr`/`SQLGetStmtAttr`
  bullet says both are host-local and send nothing to the sidecar, and lists
  `SQL_ATTR_NOSCAN`, bookmarks, async, keyset size, `SQL_ATTR_METADATA_ID`,
  `SQL_ATTR_MAX_LENGTH`, `SQL_ATTR_SIMULATE_CURSOR`, and the parameter-array
  group as host-owned substitutions or `HYC00`. The landed host answers only
  `SQL_ATTR_MAX_ROWS`, `SQL_ATTR_QUERY_TIMEOUT`, `SQL_ATTR_RETRIEVE_DATA`, the
  cursor family, the ARD/IRD headers and output pointers, the descriptor
  attributes, and `SQL_ATTR_ROW_NUMBER` locally, and forwards every other
  statement attribute by raw id and value; the sidecar owns the forwarded
  policy. `.claude/rules/wire-protocol.md` omits `set_attribute = 38` /
  `get_attribute = 39` from its request envelope list and `attribute = 16` from
  its reply list.
- Expected: the rule files track the landed surface.
- Needed: apply the updates when writes under `.claude/` are permitted; the
  harness's sensitive-file guard denies architect writes. No code change.
- Resolved 2026-12-11 by the round-2 documentation audit (D43, D45): both rules
  now state the host-owned statement set and gates, the raw-id
  `set_attribute`/`get_attribute` forward, and the sidecar-owned policy.
