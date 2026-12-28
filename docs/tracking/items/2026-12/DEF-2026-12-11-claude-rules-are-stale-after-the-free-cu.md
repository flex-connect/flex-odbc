---
id: DEF-2026-12-11-claude-rules-are-stale-after-the-free-cu
kind: def
state: resolved
status_text: resolved
title: `.claude/rules` are stale after the free_cursor release
date: 2026-12-11
track: docs
order: 130
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: docs
- Found by: coders/architect, while landing
  `2-sql-close-cursor-release-sidecar` (Phase 2)
- Observed: `.claude/rules/wire-protocol.md` still omits `free_cursor = 40` from
  the envelope list and the host-sends prose, and
  `.claude/rules/odbc-behavior.md` still says `SQLCloseCursor` and
  `SQLFreeStmt(SQL_CLOSE)` are host-local and send nothing. The task agents
  cannot edit `.claude/` — the harness guards that directory as agent
  configuration — so the two rule files were left unchanged.
- Needed: a human applies the two rule updates. Expected text:
  `free_cursor = 40` is a host-sent statement entry keyed by
  `(connection_id, statement_id)` that releases the active-cursor slot, pending
  fetch page, catalog cursor, and static snapshot while preserving prepared
  text, retained direct-execute text, and statement attributes; both close
  paths send it only with an open cursor (the no-cursor paths stay local:
  `24000` for `SQLCloseCursor`, success with no effect for `SQLFreeStmt`), and
  map a transport failure to `08S01` and a missed query deadline to `HYT00`.
- Resolved 2026-12-11 by the round-2 documentation audit (D43–D44): the wire
  rule lists `free_cursor = 40`, and the behavior rule has both close paths
  sending it with an open cursor and the no-request no-cursor paths stated.
