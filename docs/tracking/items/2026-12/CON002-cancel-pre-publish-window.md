---
id: CON002-cancel-pre-publish-window
kind: issue
state: resolved
status_text: resolved (2026-12-29, task feat-t2-cancel-pre-publish-window, PR #1084)
title: Cancel during the pre-publish window (reopen, marker drop) is lost
date: 2026-12-27
track: concurrency
priority: medium
effort: M
rationale: Cancel during the pre-publish window (reopen, marker drop) is lost
evidence: `sdk/src/sidecar.rs`, `sdk/src/odbc/handles/env.rs`, `sdk/src/odbc/connect.rs`
action: Keep the queued marker until the in-flight record is published and check it inside `write_after`'s `publish` closure; on `acquire_until` error, return `Cancelled` if the marker is tripped; for the connect path, check `ConnectCancel` after `acquire_on` (or register the queued marker before `acquire_on`).
source: docs/concurrency/agreed-findings.md
plan: PT-29
updated: 2026-12-31
---

- **Evidence.** `sdk/src/sidecar.rs:429-437,470-475`; `sdk/src/odbc/handles/env.rs:791-797,993-1011`;
  `sdk/src/odbc/connect.rs:936,1258,1418-1450,200-257`.
- **Interleaving.** (a) A request calls `acquire_on` (`env.rs:791-797`), which
  may reopen an idle-closed channel (`connect_sidecar` + handshake, up to the
  30 s handshake deadline) before `request_as` enqueues the queued marker
  (`sidecar.rs:416-418`). A cancel during the reopen finds no queued marker
  and no in-flight record (`plan_cancel` → `NoOperation`); for a connect,
  `cancel_handle_impl` signals `ConnectCancel`, but `send_connect`/
  `browse_connect` do not check `is_cancelled()` after `acquire_on` (the last
  checks are `connect.rs:936,1258`; `browse_connect` at `connect.rs:200-257`
  has none). The request then proceeds and can succeed. (b) `request_as` drops
  the queued marker at `sidecar.rs:437` before publishing the in-flight record
  at `sidecar.rs:473`; a cancel in that window (including
  `check_request_size` encoding) finds neither and is lost. (c) If
  `acquire_until` (`sidecar.rs:429`) returns `Timeout` after `cancel_queued`
  tripped the marker, `request_as` returns `Timeout` (HYT00) instead of
  `Cancelled` (HY008).
- **Consequence.** A cancel acknowledged with `SQL_SUCCESS` is lost; the
  connect/statement operation proceeds (and can block for the reopen + login
  timeout) instead of returning HY008. `SQLBrowseConnect` never checks
  `ConnectCancel` at all; `SQLDisconnect`/`SQLSetConnectAttr`/`SQLGetInfo`/
  `SQLEndTran` and statement requests have the same reopen window.
- **Problem.** The cancel marker is registered too late (after `acquire_on`)
  and dropped too early (before `publish_in_flight`); the connect path's
  host-side signal is not checked after `acquire_on`.
- **Smallest proposed fix.** Keep the queued marker until the in-flight record
  is published and check it inside `write_after`'s `publish` closure; on
  `acquire_until` error, return `Cancelled` if the marker is tripped; for the
  connect path, check `ConnectCancel` after `acquire_on` (or register the
  queued marker before `acquire_on`).
- **Scope.** One reviewable PR (`sdk/src/sidecar.rs`,
  `sdk/src/odbc/handles/env.rs`, `sdk/src/odbc/connect.rs`).
- **Status.** resolved.

- PR: #1084
- Resolved (2026-12-29, task feat-t2-cancel-pre-publish-window): the queued marker stays registered until `write_after` publishes the in-flight record and is checked inside the publish closure under the writer lock; `acquire_until` expiry after a tripped marker returns `Cancelled`; `Sidecar::cancel` serializes the queued trip and in-flight read with the writer lock; the environment session registers the queued marker before `acquire_on` and `cancel_on` trips it without an open channel; connect and browse connect check `ConnectCancel` after `ensure_connect_sidecar`.

- Task: feat-t2-cancel-pre-publish-window
