---
id: DEF-2026-12-09-claude-rules-odbc-behavior-md-still-call
kind: def
state: resolved
status_text: resolved (2026-12-09 closeout)
title: `.claude/rules/odbc-behavior.md` still calls statement cancel an advisory no-op
date: 2026-12-09
track: docs
order: 179
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: docs
- Found by: task-coder, while implementing `7-sqlcancel-statement` (Phase 7)
- Observed: the path-scoped rule ends its cancellation bullet with "A statement
  cancel is an advisory no-op `SQL_SUCCESS` until sidecar workers can
  interrupt" and says a transport failure "kills the sidecar". The host now
  sends `CancelRequest` for a matching in-flight statement and a missed cancel
  acknowledgement reports `08001` without shutting the environment down
  (`sdk/src/session.rs`, `sdk/src/odbc/ffi/cancel.rs`).
- Expected: the rule matches ADR 0002 §4 as amended and `docs/odbc-support.md`.
- Needed: an interactive session outside the queue; the queue brief forbids
  writes under `.claude/`.
