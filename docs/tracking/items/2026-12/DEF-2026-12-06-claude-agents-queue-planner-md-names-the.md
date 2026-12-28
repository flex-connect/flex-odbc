---
id: DEF-2026-12-06-claude-agents-queue-planner-md-names-the
kind: def
state: resolved
status_text: resolved
title: `.claude/agents/queue-planner.md` names the wrong queue path
date: 2026-12-06
track: odbc
order: 307
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLSetStmtAttr, SQLGetStmtAttr, SQLSetConnectAttr, SQLGetConnectAttr
- Found by: architect, while landing `5-runner-check-conclusions` (Phase 5 tooling)
- Observed: `.claude/agents/queue-planner.md:3` says the durable queue is at
  `.claude/queue/tasks.json`; the queue runner, `CLAUDE.md`, and the roadmap
  use `target/queue/tasks.json`, and the body of the same agent file already
  uses `target/queue/`.
- Resolved (2026-12-10, `fix/queue-planner-lane-assignment`): the description
  names `target/queue/tasks.json`.
- Needed: nothing.
