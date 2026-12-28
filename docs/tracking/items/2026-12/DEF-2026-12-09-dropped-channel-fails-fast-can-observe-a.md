---
id: DEF-2026-12-09-dropped-channel-fails-fast-can-observe-a
kind: def
state: resolved
status_text: resolved (2026-12-10, task `7-dropped-channel-fails-fast`)
title: `dropped_channel_fails_fast` can observe `Aborted` instead of `Closed`
date: 2026-12-09
track: cross-cutting
order: 194
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: cross-cutting
- Found by: task-reviewer, while reviewing `arch-f3-server-panic` (Phase 7)
- Observed: `sdk/src/ipc/grpc.rs` `dropped_channel_fails_fast` failed once with
  `got Aborted` after `server.shutdown()` and passed on rerun; a shutting-down
  channel can surface `Code::Cancelled` rather than `Unavailable`, so the
  round trip that races the shutdown maps to `IpcError::Aborted`.
- Expected: a dropped channel is `Closed` (ADR 0007 §3); `Cancelled` is the
  per-request abort sentinel. The status mapping itself is unchanged and
  correct; the test races the server teardown.
- Needed: make the test synchronize with the channel shutdown, or pin the
  client's shutdown behavior so `Cancelled` cannot arrive after a deliberate
  shutdown. Pre-existing; not introduced by `arch-f3-server-panic`.
- Resolved (2026-12-10, task `7-dropped-channel-fails-fast`): the test now waits
  for the server to drop every accepted connection (`wait_for_live(&server, 0)`)
  and then retries the post-shutdown round trip while the client observes the
  close; each `Aborted` is a call that raced the teardown, and the final
  asserted outcome is `Closed`. `map_status` and the `Cancelled`-as-`Aborted`
  mapping are unchanged.
