---
id: DEF-2026-12-09-the-rust-c-and-java-csv-backends-remain
kind: def
state: resolved
status_text: resolved (2026-12-11, task `2-sample-cancel-interruptible`)
title: The Rust, C#, and Java CSV backends remain non-interruptible under statement cancel
date: 2026-12-09
track: cross-cutting
order: 195
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: cross-cutting
- Found by: task-coder, while implementing `7-sqlcancel-statement` (Phase 7)
- Observed: a matching statement cancel now sends `CancelRequest`. The gRPC
  server SDK intercepts it, answers the in-flight execute/fetch with `HY008`,
  and the CSV backends ran the whole query; the late result was discarded.
  The observable behavior was correct without a backend cancel hook.
- Expected: ADR 0002 §4/§5; the SDK owns cancel interception, so a backend that
  cannot interrupt is still conformant from the application's view.
- Resolved: the shared `flex_odbc_server` session now hands each blocking call a
  cloneable `CancelToken` (`SessionHandler::call_with_cancel`, defaulting to
  `call`), and `SessionSlot::cancel` trips it with the async signal. The Rust,
  C#, and Java sample dispatch passes the token to the CSV backend, which checks
  it in every source-row and page-row loop and returns `HY008` itself. A backend
  that ignores the token keeps today's observable behavior.

- **A second in-flight data request blocks on the server handler lock instead
  of returning `HY010` (2026-12-09) — resolved (2026-12-11, task
  `7-server-second-request-hy010`).** ADR 0002 §5 says a second data request
  is `HY010` and does not close the session; the server used to reject only a
  duplicate `request_id` and then wait on the handler mutex while the first
  call ran. The shared `flex_odbc_server` session now rejects a second data
  request while one is in flight with `HY010` in the second request's own
  reply shape, leaves the first call running, and keeps the session open; a
  server-crate concurrency test pins it with a blocked first handler. The host
  still serializes data requests per environment, so this remains unreachable
  from this driver. A low-severity follow-up from the architecture audit
  (`7-code-map-evaluation`), in the shared server crate rather than the host.
- **A client certificate/private-key mismatch is detected only at the TLS
  handshake (`7-grpc-client-auth`, 2026-12-07) — resolved by
  `7-grpc-auth-material-hardening`.** The plan builder now compares the leaf
  certificate's SubjectPublicKeyInfo with the configured key's public key, so a
  mismatch is a local `IM001` at `SQLAllocHandle(ENV)`, never an establish-time
  `08001`. Encrypted private keys and passphrase sourcing are not accepted in
  v1, certificate-store selection is not a host source, and provisioning,
  issuance, and rotation automation are operator tooling (ADR 0008 decision
  10).
- **#22 idle channel reuse and shutdown — resolved by `7-grpc-idle-reuse`
  (2026-12-11).** The per-environment channel now closes after
  `TransportIdleTimeoutMs` when no request is in flight and no connection is
  connected, and the next sidecar-backed call reopens it, reruns
  `hello`/`alloc_env`, and re-allocates each disconnected DBC (ADR 0007 §5).
  The close sends no `free_env`; a server-initiated close or transport failure
  still fails fast. Cross-environment reuse and `ipc.idle.timeout.ms` remain
  unimplemented: the host never reuses another environment's session, so the
  `free_env` full-reset contract the 2026-12-05 decision required is not
  needed, because each reopen starts a fresh session. The sidecar process path
  and its Job Object item stay closed (ADR 0007 §6); the setup-provider Job
  Object remains for the process the setup engine starts
  (`platform.rs::keep_child_on_host_exit`, used by `setup_engine/provider.rs`).
- **Sample-level cancellation is capability-gated (user decision, 2026-12-05;
  backends interrupt as of 2026-12-11).** The transport is out-of-band gRPC: the
  shared server SDK advertises `supports_cancel=true` and answers the in-flight
  call with `HY008`. Since task `2-sample-cancel-interruptible` it also passes a
  per-call `CancelToken` to `SessionHandler::call_with_cancel`; the Rust, C#,
  and Java CSV samples observe it between rows and stop early. A backend that
  ignores the token keeps today's observable behavior (the late result is
  discarded).
- **The Phase 4 `sql-get-functions` spec called id 1550 unsupported — resolved
  (2026-12-08).** `docs/test-specs/phase-4/sql-get-functions.md` and its
  `get_functions_unsupported` scenario (1550 = `SQL_API_SQLCANCELHANDLE`) predated
  the cancellation exports; slice 2a makes 1550 `true`. The scenario keeps its
  original name. The fixture re-records and re-verifies the 1550 capture
  (`SQL_FALSE`) through the baseline tool's single-scenario merge; that value
  stays reference-only (only the return code is matched). The host policy is
  `SQL_SUCCESS`/`SQL_TRUE` because the host exports both `SQLCancel` and
  `SQLCancelHandle`, pinned by `test-harness/tests/connection_get_functions.rs`.
- **The sidecar cannot observe a host-local cursor close — resolved
  (2026-12-11, task `2-sql-close-cursor-release-sidecar`).** Originally
  `SQLCloseCursor` and `SQLFreeStmt(SQL_CLOSE)` were host-local (D19) and sent
  nothing, so the mock and the three CSV backends kept a connection's
  active-statement slot (D17, `SQL_MAX_CONCURRENT_ACTIVITIES = 1`) until
  `SQLFreeHandle(SQL_HANDLE_STMT)` or disconnect. The additive `free_cursor`
  now releases the slot (and the pending page, catalog cursor, and static
  snapshot) on both close paths when a cursor is open;
  `concurrency_limit_close_cursor_releases` and
  `concurrency_limit_free_stmt_close_releases` pin the close-then-execute
  release. An exhausted cursor with no close still stays active until
  free/disconnect, matching SQL Server's behavior.
- **General multiplexing and per-connection parallelism are not implemented.**
  The host serializes data requests per environment by choice; the Driver Manager
  permits out-of-band `SQLCancel` and does not require the host mutex. The first
  cancellation design is same-pipe and single-slot (ADR 0002, #1).
- **Remote/gRPC sidecars: the transport, server SDKs, and cross-language
  conformance run.** One ODBC environment opens one TLS channel to a server,
  connections share it, and `free_env` closes it (ADR 0007 §5); the unary
  `Sidecar.Call` carries the v1 envelope, and a missed deadline cancels the RPC
  without killing the session (ADR 0007 §3). The Rust, C#, and Java server SDKs
  are in `crates/flex-odbc-server` and the two samples. The harness runs the
  lifecycle, query, and function-replay tiers with the checked-in
  `function-baselines`/`query-baselines` oracles against an in-process Rust
  listener (`test-harness/tests/grpc_conformance.rs`), the compiled Rust
  sample, and the C# and Java sample servers through the start-once `--sidecar`
  fixture (`docs/test-specs/phase-7/grpc-cross-language-host-tiers.md`).
  `scripts/test.ps1` runs the base lifecycle through the DLL plus the library
  golden waves for all three samples; the `rust-sample`, `csharp-sample`, and
  `java-sample` CI jobs run the base lifecycle and both golden waves in DLL
  mode against each server. The full request matrix is explicit: the C# and
  Java router tests walk every protocol-v1 body, and the server suites mirror
  the Rust SDK's 64 MiB bound, TLS-only listener, token/mTLS auth, cancel, and
  bounded idle-close cases. The `grpc-conformance` and `grpc-mtls-conformance`
  jobs keep the in-process Rust tiers and the cross-language mutual-TLS cases
  green; the matrix exercises a configured client CA with no bearer token, a
  rejected handshake for a missing or untrusted client certificate, and a
  successful mTLS handshake/session in Rust, C#, and Java. The operator surface
  is in `docs/grpc-deployment.md`: registry keys, loopback/remote examples, the
  `IM001`/`08001`/`08S01` mapping, and the timeout and bounded idle-close
  policy. The credential lifecycle and its host/tooling boundary are settled
  in ADR 0008 decision 10 and the deployment guide; deployment automation
  (endpoint provisioning, certificate and token distribution, rotation) is
  operator-owned tooling outside this repository. The server-side authorization
  decision point landed (ADR 0007 §4a); remote audit shipping remains
  operator-owned. The C# and Java servers load the whole certificate chain from the
  PEM (leaf first) and present its intermediates, so only the root CA must be
  reachable through the platform trust store (2026-12-11, task
  `7-grpc-server-chain-loading`). The transport imposes an
  internal 1 s connect timeout so an unreachable endpoint fails fast.
- **The Rust sample's gRPC cancel is not an interruptible backend.** The
  server SDK advertises `supports_cancel` on the gRPC hello and answers the
  cancelled call with `HY008` as soon as a cancel arrives, but the sample's
  `CsvBackend` runs on a blocking handler that cannot be interrupted. The late
  handler result is discarded and the next call proceeds after it returns.
  This is the sample backend's limitation, not a protocol change; a backend
  that can stop work can use the same SDK surface.
- **ODBC asynchronous execution is out of scope.** `SQL_ATTR_ASYNC_ENABLE`,
  `SQL_STILL_EXECUTING`, `SQLCompleteAsync`, and polling are not implemented; the
  Driver Manager's per-handle rules are recorded in ADR 0002.
- **Parent teardown is not locally atomic.** `SQLFreeHandle` checks the child
  set and then tears down; the Driver Manager is expected to serialize that
  against child allocation. Direct-FFI callers must not race a parent free. A
  future transport-level close marker (gRPC or equivalent) will restore the
  local reservation before the RPC.
- **Idle channel reuse/shutdown is implemented (ADR 0007 §5).** The host
  closes a channel with no request in flight and no connected connection after
  `TransportIdleTimeoutMs`, and the next sidecar-backed call reopens it; an
  idle close sends no `free_env`, and `SQLFreeHandle(ENV)` sends `free_env`
  only when the channel is open. There is no cross-environment pool.
- **Fetch is pull/unary.** The host asks for rows only from `SQLFetch` and
  `SQLFetchScroll`; there is no server-initiated streaming.
