---
id: CMP025-deadline-exceeded-timeout-mapping
kind: issue
state: resolved
status_text: resolved (2026-12-28, task C5, PR #1066)
title: gRPC DeadlineExceeded is treated as a fatal protocol error (08S01) instead of a timeout (HYT00).
date: 2026-12-27
track: compliance
priority: high
effort: S
rationale: gRPC DeadlineExceeded is treated as a fatal protocol error (08S01) instead of a timeout (HYT00).
evidence: `sdk/src/ipc/grpc.rs`, `sdk/src/error.rs`, `sdk/src/odbc/response.rs`
action: Map `Code::DeadlineExceeded` to the per-request timeout (`IpcError::Timeout`) so the call returns `HYT00`/`HYT01` and the session stays alive; add a unit test next to the message-limit case in `status_mapping_is_explicit` (`sdk/src/ipc/grpc.rs:1943`).
source: docs/compliance/agreed-findings.md
plan: PT-01
updated: 2026-12-31
---

- **Defect.** `with_deadline` attaches the operation deadline as `grpc-timeout`
  (`sdk/src/ipc/grpc.rs:683-700`). `map_status` maps `Cancelled`, `Unavailable`,
  auth codes, `FailedPrecondition`, `ResourceExhausted`, the message-limit text,
  and handler-panic `Internal`; every other code, including
  `Code::DeadlineExceeded`, falls to `IpcError::Protocol`
  (`sdk/src/ipc/grpc.rs:807-826`). `is_fatal` treats `Protocol` as fatal
  (`:842-847`); `transport_applied_fate` does not list `Protocol`
  (`sdk/src/error.rs:572-582`); `request_failure` sets `Fate::ShutdownTransport`
  for a non-per-request error (`sdk/src/odbc/response.rs:42-73`), and only
  `IpcError::Timeout` gets the timeout SQLSTATE (`:48-56`).
- **Impact.** When the client-side gRPC deadline expires before the host's own
  timer, tonic reports `DeadlineExceeded`; the host reports `08S01` and shuts
  the session down instead of `HYT00`/`HYT01`. Clients that treat `08S01` as
  connection loss reconnect or drop the connection; every other connection on
  the session fails until the environment is freed.
- **Authority.** The wire rule says a missed deadline cancels only that RPC and
  keeps the session usable (`.claude/rules/wire-protocol.md:150`);
  `docs/developer/sidecar-guide.md:1335-1342` says the server answers `HYT00` in
  the envelope, not a gRPC `DeadlineExceeded` status.
- **Fix shape.** Map `Code::DeadlineExceeded` to the per-request timeout
  (`IpcError::Timeout`) so the call returns `HYT00`/`HYT01` and the session
  stays alive; add a unit test next to the message-limit case in
  `status_mapping_is_explicit` (`sdk/src/ipc/grpc.rs:1943`).
- **Decision (2026-12-27, owner).** Option 1: keep the ODBC timeout attributes
  (`SQL_ATTR_QUERY_TIMEOUT`/`SQL_ATTR_LOGIN_TIMEOUT`/`SQL_ATTR_CONNECTION_TIMEOUT`)
  as the deadline source and map `Code::DeadlineExceeded` to `IpcError::Timeout`
  so the call returns `HYT00`/`HYT01` and the session stays usable. Option 2
  (`SQL_STILL_EXECUTING`) is not chosen.
- **Status (2026-12-27).** Open (High). From the Grok review reconciliation
  (Grok 2026-12-24 H2); re-verified at HEAD `b1dc7d0c`.
- PR: #1066
- Resolved (2026-12-28, task C5): `map_status` maps `Code::DeadlineExceeded`
  and tonic's server timeout cancellation to `IpcError::Timeout { deadline_ms }`
  with the call's whole-millisecond budget, so `request_failure` posts
  `HYT00`/`HYT01` and the session stays usable; tests
  `deadline_exceeded_maps_to_a_per_request_timeout` and
  `a_server_expired_grpc_timeout_is_a_per_request_timeout` in
  `sdk/src/ipc/grpc.rs`.
