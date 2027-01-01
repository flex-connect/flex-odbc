---
id: SEC010-deadline-exceeded-ipc-protocol
kind: issue
state: resolved
status_text: resolved (2026-12-28, task C5, PR #1066)
title: A gRPC `DeadlineExceeded` maps to fatal `IpcError::Protocol`, so a timed-out call shuts the session down
date: 2026-12-27
track: security
priority: high
effort: S
rationale: A gRPC `DeadlineExceeded` maps to fatal `IpcError::Protocol`, so a timed-out call shuts the session down
evidence: `sdk/src/ipc/grpc.rs`, `sdk/src/error.rs`
action: map `Code::DeadlineExceeded` to `IpcError::Timeout { deadline_ms }` (or a per-request timeout error) in `map_status`; add a test where the server lets `grpc-timeout` expire.
source: docs/security/agreed-findings.md
plan: PT-01
updated: 2026-12-31
---

- Evidence: `sdk/src/ipc/grpc.rs:807-826` (`map_status` has no
  `Code::DeadlineExceeded` arm; the fallback at `:820-824` returns
  `IpcError::Protocol`); `sdk/src/ipc/grpc.rs:842-847` (`is_fatal` treats
  `Protocol` as fatal); `sdk/src/ipc/grpc.rs:523-530` (`Shared::record` marks
  the transport dead on a fatal error); `sdk/src/ipc/grpc.rs:587-591`
  (`GrpcReceiver::recv` marks the transport dead on `Protocol`);
  `sdk/src/error.rs:572-582` (`transport_applied_fate` excludes `Protocol`);
  `sdk/src/ipc/grpc.rs:683-700` (`with_deadline` attaches `grpc-timeout`);
  `sdk/src/config.rs:49` (`DEFAULT_TRANSPORT_MAX_CALL` 300 s);
  `sdk/src/session.rs:607-618,629-631` (the host's local timer maps a missed
  deadline to `IpcError::Timeout`, which keeps the session).
- Problem: when the gRPC `grpc-timeout` expires, the peer/tonic reports
  `DeadlineExceeded`; `map_status` turns it into `Protocol`, which is fatal, so
  the whole session is torn down instead of returning a per-request timeout
  (`HYT00`). The result depends on which timer wins the race: the host's local
  timer keeps the session, the gRPC status kills it.
- Smallest proposed fix: map `Code::DeadlineExceeded` to
  `IpcError::Timeout { deadline_ms }` (or a per-request timeout error) in
  `map_status`; add a test where the server lets `grpc-timeout` expire.
- Decision (2026-12-27, owner): option 1 — keep the ODBC timeout attributes
  (`SQL_ATTR_QUERY_TIMEOUT`/`SQL_ATTR_LOGIN_TIMEOUT`/`SQL_ATTR_CONNECTION_TIMEOUT`)
  as the deadline source and map `Code::DeadlineExceeded` to `IpcError::Timeout`
  so the call returns `HYT00`/`HYT01` and the session stays usable; option 2
  (`SQL_STILL_EXECUTING`) is not chosen.
- Scope: one PR in `sdk/src/ipc/grpc.rs` plus a test. Status: **open**.
- Policy: violates the resilience lens ("deadline propagation"); a timed-out
  call must not tear down the session.
- From the Grok review reconciliation (Grok 2026-12-24 H1); re-verified at HEAD
  `ea76897d`.
- Task: C5
- PR: #1066
- Resolved (2026-12-28, task C5): `map_status` maps `Code::DeadlineExceeded`
  and tonic's server timeout cancellation (`Cancelled` `"Timeout expired"`) to
  `IpcError::Timeout { deadline_ms }` with the call's whole-millisecond budget,
  so `request_failure` posts `HYT00`/`HYT01` and the session stays usable;
  tests `deadline_exceeded_maps_to_a_per_request_timeout` and
  `a_server_expired_grpc_timeout_is_a_per_request_timeout` in
  `sdk/src/ipc/grpc.rs`. ADR 0044 (2026-12-30) removed the
  `TransportMaxCallMs` backstop cited in the evidence; the deadline source is
  now the ODBC attribute only.
