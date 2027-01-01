---
id: ARC029-deadline-exceeded-fatal-protocol
kind: issue
state: resolved
status_text: resolved (2026-12-28, task C5, PR #1066)
title: gRPC `DeadlineExceeded` maps to fatal `Protocol`, so a query timeout can shut down the session instead of returning `HYT00`
date: 2026-12-27
track: architecture
priority: high
effort: S
rationale: gRPC `DeadlineExceeded` maps to fatal `Protocol`, so a query timeout can shut down the session instead of returning `HYT00`
evidence: `sdk/src/ipc/grpc.rs`, `sdk/src/error.rs`, `sdk/src/odbc/response.rs`, `sdk/src/odbc/handles/channel.rs`
action: map `Code::DeadlineExceeded` to the per-request timeout (`IpcError::Timeout` or `Server`) so the session stays usable; add a unit test next to the message-limit case in `status_mapping_is_explicit` at `sdk/src/ipc/grpc.rs:1942-2030`.
source: docs/architecture/agreed-findings.md
plan: PT-01
updated: 2026-12-31
---

- Evidence:
  - `sdk/src/ipc/grpc.rs:683-700` (`with_deadline`) attaches the operation's
    absolute deadline as `grpc-timeout`; `:807-826` (`map_status`) handles
    `Cancelled`, `Unavailable`, auth codes, `FailedPrecondition`,
    `ResourceExhausted`, the message-limit text, and handler-panic `Internal`;
    every other code, including `Code::DeadlineExceeded`, falls to
    `IpcError::Protocol` at `:820-824`.
  - `sdk/src/ipc/grpc.rs:842-847` (`is_fatal`) treats `Protocol` as fatal;
    `sdk/src/error.rs:572-582` (`transport_applied_fate`) does not list
    `Protocol`; `sdk/src/odbc/response.rs:61-65` sets
    `Fate::ShutdownTransport`; `sdk/src/odbc/error.rs:106-112` (`finish`) calls
    `env.shutdown()`.
  - `sdk/src/odbc/handles/channel.rs:62-70` has `HostOnly`, `Open`,
    `IdleClosed`, `Dead`; only `IdleClosed` reopens (`:198-268`).
  - The normative wire rule says a missed deadline cancels only that RPC and
    keeps the session usable (`.claude/rules/wire-protocol.md`, "Data dispatch
    is ordered" bullet); `docs/developer/sidecar-guide.md:1335-1342` says the
    server answers `HYT00` in the envelope, not a gRPC `DeadlineExceeded`
    status; `docs/test-specs/phase-10/server-resource-bounds.md:155-159,391-394`
    records that `map_status` treats unknown statuses as fatal and `sdk/` is out
    of scope.
- Problem: the host sends the same absolute deadline to the server and enforces
  it locally. When the client-side gRPC deadline expires first, tonic reports
  `DeadlineExceeded`; `map_status` turns that into fatal `Protocol`, so a query
  that hits `SQL_ATTR_QUERY_TIMEOUT` can shut down every connection on the
  session instead of returning `HYT00`. The two timeouts race, and no code
  handles `DeadlineExceeded`; the phase-10 spec records the fatal mapping as
  out of scope.
- Smallest fix: map `Code::DeadlineExceeded` to the per-request timeout
  (`IpcError::Timeout` or `Server`) so the session stays usable; add a unit test
  next to the message-limit case in `status_mapping_is_explicit` at
  `sdk/src/ipc/grpc.rs:1942-2030`.
- Scope: one PR in `sdk/src/ipc/grpc.rs` plus the unit test.
- Decision (2026-12-27, owner): option 1 — keep the ODBC timeout attributes as
  the deadline source (`SQL_ATTR_QUERY_TIMEOUT` for query/catalog,
  `SQL_ATTR_LOGIN_TIMEOUT` for connect/auth, `SQL_ATTR_CONNECTION_TIMEOUT` for
  info/describe/attribute/disconnect) and map `Code::DeadlineExceeded` to
  `IpcError::Timeout` so `request_failure` posts the operation's timeout
  SQLSTATE (`HYT00` for query/login, `HYT01` for connection) and the session
  stays usable. Option 2 (a `SQL_STILL_EXECUTING` response path) is not chosen.
- Classification: documented-rule violation (wire rule) / transport error
  mapping.
- Counter-round: accepted (high) from the Grok review reconciliation (Grok H1);
  re-verified at `b91f730c`.
- Status: open (high).
- Task: C5
- PR: #1066
- Resolved (2026-12-28, task C5): `map_status` maps `Code::DeadlineExceeded`
  and tonic's server timeout cancellation to `IpcError::Timeout { deadline_ms }`
  with the call's whole-millisecond budget, so `request_failure` posts the
  operation's timeout SQLSTATE (`HYT00`/`HYT01`) and the session stays usable;
  tests `deadline_exceeded_maps_to_a_per_request_timeout` and
  `a_server_expired_grpc_timeout_is_a_per_request_timeout` in
  `sdk/src/ipc/grpc.rs`.
