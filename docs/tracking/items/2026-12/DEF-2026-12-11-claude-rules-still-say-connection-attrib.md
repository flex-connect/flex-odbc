---
id: DEF-2026-12-11-claude-rules-still-say-connection-attrib
kind: def
state: resolved
status_text: resolved
title: `.claude/rules` still say connection attributes are host-local
date: 2026-12-11
track: odbc
order: 151
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLSetStmtAttr, SQLGetStmtAttr, SQLSetConnectAttr, SQLGetConnectAttr
- Found by: task-tester while freezing the connection attribute pass-through
  (`5-sql-connect-attr-sidecar-passthrough`), Phase 5
- Observed: `.claude/rules/odbc-behavior.md`'s `SQLSetConnectAttr`/
  `SQLGetConnectAttr` bullet says both are host-local and send nothing to the
  sidecar, and lists every record/read-back and error as host-produced. The
  landed surface splits them: the host owns only the `SQL_ATTR_CONNECTION_DEAD`
  report, the pending-result `24000`, the post-connect `SQL_ATTR_PACKET_SIZE`
  `HY011`, the handle/connection-state gate, the `SQL_ATTR_CURRENT_CATALOG`
  character ABI, and the `SQL_ATTR_LOGIN_TIMEOUT`/`SQL_ATTR_CONNECTION_TIMEOUT`
  deadline mirror. Every other connection attribute forwards by raw
  `SQL_ATTR_*` id and value to a per-connection sidecar store, which owns the
  `HY024`/`HYC00`/`HY092`/`HY009` policy and readback (ANSI and wide).
  `.claude/rules/wire-protocol.md` still omits `set_attribute = 38`,
  `get_attribute = 39`, and `attribute = 16`, the same residual as the
  2026-12-11 statement-attribute entry above; this entry extends that note to
  the connection scope.
- Expected: the rule files track the landed surface.
- Needed: apply the updates when writes under `.claude/` are permitted; the
  harness's sensitive-file guard denies architect writes. No code change. No
  earlier connection-attribute entry was open; this records the residual.
- Resolved 2026-12-11 by the round-2 documentation audit (D43, D45): both rules
  now state the host-owned connection gates and deadline mirror, the raw-id
  forward, and the sidecar-owned policy and error mapping.
