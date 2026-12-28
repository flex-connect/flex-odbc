---
id: DEF-2026-12-16-claude-rules-call-lifetime-statements-ar
kind: def
state: resolved
status_text: resolved (2026-12-20, docs/rules-sweep)
title: `.claude/rules` call-lifetime statements are stale
date: 2026-12-16
track: cross-cutting
order: 83
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: cross-cutting
- Found by: architect, after the `10-call-lifetime` implementation.
- Observed: the lane cannot write under `.claude/`, so two path-scoped rules
  still describe the pre-change behavior.
- `odbc-behavior.md`: (a) the `SQLFreeHandle(SQL_HANDLE_STMT)` bullet says the
  `free_stmt` reply and any IPC error are ignored; a failed notice now records
  `08S01` on the environment, and a statement in `SQL_NEED_DATA` is `HY010`
  with the handle valid. (b) The `SQLCancel`/`SQLCancelHandle` bullet lacks the
  queued-request `HY008` (no frame sent), the need-data sequence end, the
  diagnostics preservation, and the finished-first `SQL_SUCCESS`. (c) The
  `SQLDisconnect` bullet lacks the `01002`/`SQL_SUCCESS_WITH_INFO` result for a
  failed notice. (d) The need-data `HY010` gate matrix for the nine entrypoints
  is not stated.
- `wire-protocol.md`: the dispatch bullet should say the host attaches the
  remaining ODBC deadline as `grpc-timeout`, and the server keeps its data slot
  busy until the handler returns (a concurrent data call is `HY010`).
- Needed: an operator applies the rule edits outside the lane (a follow-up docs
  PR; the lane guard refuses `.claude/` writes).
- Resolved: `odbc-behavior.md` now states the finished-first `SQL_SUCCESS`,
  queued-request `HY008`, need-data sequence end, and diagnostics preservation
  for `SQLCancel`/`SQLCancelHandle`; the `01002`/`SQL_SUCCESS_WITH_INFO`
  failed-notice result and `HYT01` timeout for `SQLDisconnect`; the `08S01`
  failed-notice record and `HY010` need-data refusal for
  `SQLFreeHandle(SQL_HANDLE_STMT)`; and the full need-data `HY010` gate matrix.
  `wire-protocol.md` now states the `grpc-timeout` attachment (enforced by
  tonic's `GrpcTimeout` layer, not parsed by the server) and the busy data slot.
