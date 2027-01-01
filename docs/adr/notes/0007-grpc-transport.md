# ADR 0007 notes — gRPC/remote transport — selection, framing contract, and session fate

Companion notes for [ADR 0007](../0007-grpc-transport.md). Extracted 2027-01-01.
The ADR is the decision record; this file holds non-decision material only
(implementation status, staged slices, effect lists, follow-ups, migration,
roadmap amendment, tests and documentation).

## Implementation status

- **Prerequisites, landed:** `7-transport-seam` (#163, message-level
  `SessionTransport` and removal of the stale socket comment), `7-transport-deadline`
  (#170, deadline/abort through the seam), `7-session-supervisor` (#172,
  transport-agnostic `Session`), and `7-process-supervisor` (#173,
  `ProcessSupervisor` composed under `Sidecar`).
- **Config and framing, landed:** `7-transport-config` (#176, G4:
  `transport.type`, conditional `implementation.cmd`, docs) and
  `7-frame-conformance-vector` (G5 part 1, host and Rust sample, #178) with its
  C#/Java part `7-frame-vector-csharp-java` (G5 part 2, #179).
- **Service definition, landed (`7-grpc-service-definition`):**
  `proto/service.proto` defines the single unary `Sidecar.Call(Request)`
  binding over the same envelope. Tonic is always compiled; the Rust binding
  reuses the crate's `Request`/`Response` through `extern_path`, and the C#
  (`Grpc.Tools`) and Java (`protoc-gen-grpc-java`) sample hooks generate the
  stubs. No envelope field or `PROTOCOL_VERSION` changed.
- **Transport client, landed (`7-grpc-transport-client`):**
  `sdk/src/ipc/grpc.rs` implements the blocking `SessionTransport` over the
  unary `Sidecar.Call`: one process-wide tokio runtime, one unary task per
  request, the 64 MiB encode/decode bound, explicit tonic-status to `IpcError`
  mapping, abort cancelling in-flight calls and unblocking `recv`, and
  fail-fast after an unrecoverable transport failure. Its tests run in the
  default build: `cargo test -p flex-odbc --lib`.
- **Session composition, landed (`7-grpc-session-composition`):**
  `Sidecar::connect_grpc` opens one channel to `transport.endpoint` and reuses
  `Session` dispatch unchanged. `alloc_env` shares the `hello` → `alloc_env`
  handshake and capacity negotiation. A missed deadline cancels the in-flight
  RPC and keeps the session alive (decision 3); `SessionAbort::close` is the
  terminal action that unblocks the reader so teardown joins without detaching
  a thread. Slice 4 removed the pipe and the feature gate, so `connect_grpc` is
  the only constructor and tonic is always built.
- **Server SDK (Rust), landed (`7-grpc-server-sdk-rust`):**
  `crates/flex-odbc-server` provides a TLS-only listener, bearer-token and/or
  mutual-TLS authentication before dispatch, one application session per
  accepted channel, cancel interception that reports `HY008` on the cancelled
  call, the 64 MiB message bound, a bounded idle close, exactly-once session
  cleanup, and stderr-only logging. The Rust sample serves its unchanged
  `CsvBackend` + `RequestRouter` through it.
- **End-to-end conformance, landed (`7-grpc-conformance`):**
  `test-harness/tests/grpc_conformance.rs` starts an in-process TLS server with
  minted PKI and drives the same `DriverApi` lifecycle, query, and
  function-replay tiers over the remote transport, including the
  `transport_applied_fate` host rule: a missed deadline loses the request, not
  the session. The harness CLI's `--sidecar` path starts each command as a gRPC
  server and runs the lifecycle and golden tiers against the in-process CSV
  session, and the DLL query tier step in the CI `test` job keeps the tier
  green.
- **Server SDKs (C# and Java), landed
  (`7-grpc-server-sdks-csharp-java`):** each sample serves the same unary
  `Sidecar.Call` over a TLS-only listener with bearer-token and/or mutual-TLS
  authentication before dispatch, one application session per accepted
  channel, cancel interception with `HY008` on the cancelled call, the 64 MiB
  message bound, a bounded idle close, exactly-once session cleanup, and
  stderr-only logging. The C# sample uses Kestrel/ASP.NET Core gRPC and the
  Java sample `NettyServerBuilder`; both keep their unchanged
  `RequestRouter`/backend and expose the same TLS/token flag surface as the
  Rust sample. A minimal handshake/`alloc_env`/`free_env` conformance run per
  language is in each sample's test suite.
- **Authorization decision point, landed
  (`7-grpc-authorization-policy`):** the Rust, C#, and Java server SDKs expose
  the §4a policy hook over the listener identity and request context, deny a
  governed request with SQLSTATE `42000` in its ordinary reply shape, and
  render a fixed, sanitized stderr audit line per decision. Lifecycle,
  teardown, and cancel entries stay exempt; there is no proto field, capability
  bit, or host change. The contract and cases are in
  `docs/test-specs/phase-7/authorization-policy.md`.
- **Deployment guide, documented (`7-grpc-deployment-docs`):**
  [docs/developer/grpc-deployment.md](../../developer/grpc-deployment.md) is the operator reference:
  the gRPC-only build, property keys, loopback mTLS/token and remote mTLS
  examples, endpoint and trust-root rules, authentication-material
  provisioning, the `IM001`/`08001`/`08S01` mapping, timeouts and session
  fate, the server idle policy, and verification.
- **gRPC-only, landed:** decisions 6 and 7 are implemented. The ordered slices
  in `docs/test-specs/phase-7/grpc-only-transport.md` landed through the slice-4
  pipe flip: attribute-derived deadlines, the gRPC fixture infrastructure, the
  pipe removal and grammar flip, and the removal of the `grpc` feature. The
  slice-5 current-facing documentation pass remains; it is recorded in
  `docs/tracking/items/` and `docs/audits/architecture/doc-code-audit.md`.
- **Host idle close and transparent reopen, landed
  (`7-grpc-idle-reuse`):** the environment channel closes after
  `TransportIdleTimeoutMs` with no request in flight and no connected
  connection, and the next sidecar-backed call reopens it, reruns the
  handshake, and re-allocates the disconnected connections (decision 5). The
  coverage is `test-harness/tests/grpc_idle_reuse.rs` per
  `docs/test-specs/phase-7/grpc-idle-reuse.md`; there is no wire change.
- **Transport runtime and liveness, landed (`10-transport-runtime`):** one
  process-wide four-worker tokio runtime (`flex-odbc-grpc`) serves every
  channel. A transport close aborts its dispatch task and drops the channel, so
  the peer observes the close; the runtime is never shut down and a later
  transport reuses it. Every endpoint applies the HTTP/2 and TCP keepalive
  above; the `TransportMaxCallMs` backstop this slice added was removed by ADR
  0044 (amending ADR 0007 decision 7). The module is pinned with
  `GetModuleHandleExW(FROM_ADDRESS | PIN)` before the first runtime, launcher,
  or presenter thread, so a thread that outlives the DLL cannot execute
  unmapped code. A panic in a spawned call task removes its in-flight entry and
  reports one per-request `HY000`; the session stays usable.
- **Server resource bounds, landed (`10-server-resource-bounds`):** the Rust
  server SDK rejects a non-v1 envelope with `FailedPrecondition`, allows at
  most one `hello` per channel, creates sessions lazily after authentication
  under `max_connections`, applies `max_concurrent_streams`,
  `concurrency_limit_per_connection`, and TCP/HTTP2 keepalive to the tonic
  builder, reaps a connected session after `connected_idle_timeout` without
  busy-polling, and bounds each call by `call_timeout` (default zero, disabled
  per ADR 0044; an operator may set a positive value), answering `HYT00` in the
  envelope reply. The server does not
  parse the incoming `grpc-timeout` header; tonic's `GrpcTimeout` layer keeps
  enforcing it unchanged. The TLS configuration and `ServerConfig` are shared
  across connections. The contract is
  `docs/test-specs/phase-10/server-resource-bounds.md`.
- **Not implemented:** deployment automation. There is no remote endpoint
  provisioning, certificate rotation, or token-provisioning automation, and no
  full cross-language conformance matrix beyond the minimal handshake path.
  The server SDKs' bounded idle close remains the server-side session policy.
  This ADR records the decisions they must follow; it does not implement them.
  The authentication-material contract is recorded in ADR 0008.
