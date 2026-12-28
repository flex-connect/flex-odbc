---
id: DEF-2026-12-23-sql-browse-connect-wire-rule
kind: def
state: resolved
status_text: resolved (2026-12-24, interactive apply)
title: `.claude/rules/wire-protocol.md` lacks the `browse_connect` envelope entry and `supports_browse_connect` capability
date: 2026-12-23
track: odbc
order: 12
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLBrowseConnect, SQLBrowseConnectW
- Found by: task-coder, while implementing phase-6 `sql-browse-connect`.
- Observed: the additive browse wire contract is implemented in
  `proto/connection.proto`, `proto/driver.proto`, the host, the mock, and the
  Rust/C#/Java samples, but `.claude/rules/wire-protocol.md` still lists the
  envelope only through `enumerate = 43` and has no capability bullet for
  `HelloRequest.supports_browse_connect = 19` /
  `HelloResponse.supports_browse_connect = 26`. The lane cannot write
  `.claude/`.
- Expected: the envelope list includes the capability-gated
  `browse_connect = 47` request and `browse_connect = 18` reply, notes that the
  host sends it only when the sidecar advertised `supports_browse_connect`, and
  a new capability bullet records `BrowseConnectRequest { connection_id,
  in_connection_string }`, `BrowseConnectResponse { success, sql_state,
  error_message, complete, out_connection_string, diagnostics }`, the
  capability gating, and the no-`PROTOCOL_VERSION`-bump rule.
- Needed: an operator edit to `.claude/rules/wire-protocol.md` following
  `docs/agent-changes/browse-connect-wire-rule.md`.
- Resolved (2026-12-24, interactive apply): `.claude/rules/wire-protocol.md`
  now lists the capability-gated `browse_connect = 47` request and
  `browse_connect = 18` reply in the envelope, notes the host sends it only
  when the sidecar advertised `supports_browse_connect`, and carries the new
  browse capability bullet (`HelloRequest.supports_browse_connect = 19`,
  `HelloResponse.supports_browse_connect = 26`, no `PROTOCOL_VERSION` bump).
