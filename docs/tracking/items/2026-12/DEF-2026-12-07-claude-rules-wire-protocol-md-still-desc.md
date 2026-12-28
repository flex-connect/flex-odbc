---
id: DEF-2026-12-07-claude-rules-wire-protocol-md-still-desc
kind: def
state: resolved
status_text: resolved (2026-12-09 closeout)
title: `.claude/rules/wire-protocol.md` still describes the pipe-only wire
date: 2026-12-07
track: docs
order: 233
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: docs
- Found by: architect, while writing `7-grpc-deployment-docs`
- Observed: after the slice-4 flip, the path-scoped rule still describes the
  4-byte frame codec, stdin/stdout, one process per environment, the pipe
  writer thread, `ipc.timeout.ms`, and deadline kill/reap. It does not describe
  the version-1 envelope over the unary gRPC `Sidecar.Call` with TLS and
  `authorization: Bearer` metadata on every call (including cancel), the 64 MiB
  bound, or attribute-derived deadlines with cancel-out-of-band and session
  survival. `.claude/rules/odbc-behavior.md`'s connection bullet still says
  `SQLAllocHandle(ENV)` "spawns the sidecar". The queue brief forbids writes
  under `.claude/` (the harness guards it).
- Expected: a gRPC-only rewrite — same `PROTOCOL_VERSION` and envelope, no
  frame prefix, TLS-only endpoint, auth metadata on every call including
  cancel, the 64 MiB bound, attribute-derived deadlines, and
  environment-opens-a-channel wording.
- Needed: an interactive session outside the queue.
