---
id: DEF-2026-12-07-claude-rules-wire-protocol-md-treats-dea
kind: def
state: resolved
status_text: resolved (2026-12-09 closeout)
title: `.claude/rules/wire-protocol.md` treats deadline kill/reap as transport-neutral
date: 2026-12-07
track: tooling
order: 252
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: tooling
- Found by: architect, while refreshing the gRPC status surface
  (`7-grpc-status-refresh`)
- Observed: the deadline bullet and the process bullet still describe the pipe:
  a missed per-request deadline "kills and reaps the sidecar", and one process
  is spawned per environment. After slice 4 the only transport is TLS gRPC:
  a missed deadline cancels the in-flight RPC and keeps the session, deadlines
  come from the ODBC attributes, and `SQLAllocHandle(ENV)` opens a channel.
- Expected: the rule should state the gRPC behavior — attribute-derived
  deadlines, cancel-in-flight on expiry with the session kept, and
  environment-opens-a-channel wording.
- Needed: apply in the same `.claude/` rewrite as the pipe-only entry above;
  the harness's sensitive-file guard denies architect writes. No code change.
