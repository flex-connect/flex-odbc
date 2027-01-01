# gRPC end-to-end conformance (Phase 7)

Task: `7-grpc-conformance`. Branch: `feat/grpc-conformance`.
The `7-grpc-mtls-conformance` follow-up appends its frozen contract in
"Mutual-TLS cross-language matrix" below.
Frozen contract for `task-coder`; the architect owns this file.

There is no ODBC entrypoint and no SQL Server capture. `task-tester` is not
applicable in its capture role: no baseline scenario, `REQUIRED_SCENARIOS`
change, or `test-data/expected/*` change exists. The oracle is the new harness
tests below. No `function-baselines.json` / `query-baselines.json` change, no
export-table change, no `proto/*.proto` or `PROTOCOL_VERSION = 1` change, and
no change to the pipe frame bytes.

## Normative sources

The Microsoft ODBC reference has no page for this task: the behavior is the
transport/session contract the host already implements and the server SDK
already serves. The normative text is the decision record.

- ADR 0007 §2: one `Request` maps to one unary `Call` returning one `Response`;
  the envelope, not the pipe frame, is the contract; the 64 MiB bound applies;
  cancel is a second concurrent `Call`.
- ADR 0007 §3 below (timeout/session fate).
- ADR 0007 §5 below (one environment, one session, one channel).
- ADR 0008 §5 below (SQLSTATE mapping).
- ADR 0008 §6 below (abort grace).
- ADR 0002 §2 below (per-request deadline).
- ADR 0002 §4 below (out-of-band cancellation).

### ADR 0007 §3 (timeout/session fate), verbatim

Note (2026-12-09, `7-grpc-abort-grace`): the grace-period bullet below is
superseded; ADR 0007 §3 now states the sentinel guarantee and no watchdog. The
digest below is the text this task captured.

> For a transport with native deadlines and cancellation, a missed
> `ipc.timeout.ms` deadline cancels the in-flight RPC and reports the existing
> transport-failure SQLSTATE: `08001` when the timed-out request was
> establishing the environment or a connection, `08S01` when it interrupted an
> operation on an established connection (ADR 0002 §2, unchanged).
>
> It does not kill the session:
>
> - ADR 0002 §2's kill-and-reap rule exists because the pipe cannot interrupt a
>   synchronous `read_exact`. `SessionAbort` was introduced by
>   `7-transport-deadline` exactly so the seam can express "unblock `recv`"
>   without prescribing a process kill.
> - The gRPC `SessionAbort` cancels the in-flight call (and any cancel call)
>   through its deadline or cancellation token. That unblocks `recv`, which is
>   the seam's contract, and leaves the channel and the environment's other
>   protocol state intact.
> - The session is marked dead only on an unrecoverable transport failure: the
>   channel closed, authentication or authorization failed, the protocol
>   version is unsupported, or the reply is malformed. Later calls then fail
>   fast without blocking, exactly as a dead pipe sidecar does today.
> - If cancellation does not unblock `recv` within a bounded grace period, the
>   transport may tear down the channel and mark the environment dead. That is
>   the backstop, not the first response.
>
> This is a deliberate, recorded difference from the pipe: a timeout loses the
> request, not the session. The `Session` dispatch state machine carries over
> unchanged, but the gRPC composition must not call the pipe's
> `abort_session` policy (which sets `dead` and clears every waiter) on a
> per-request timeout. Splitting per-request abort from session death is part of
> the gRPC implementation; the landed `SessionTransport` / `SessionAbort` seam
> is what makes it expressible without forking the dispatcher.
>
> Cancel keeps its existing protocol semantics: capability-negotiated by
> `HelloResponse.supports_cancel`, `HYC00` when the sidecar does not advertise
> it, `HY008` on the original call when the cancel wins, and no cancel frame to
> a sidecar that did not advertise support. A transport may implement the cancel
> as a second unary RPC or as RPC cancellation, but the observable ODBC
> behavior and the `CancelRequest`/`CancelResponse` contract do not change.

### ADR 0007 §5 (one environment, one session, one channel), verbatim

> The ODBC ownership model does not change. An environment owns exactly one
> sidecar session today (`Environment.sidecar`, an `Arc<Sidecar>`), all
> connections share it, and one data request is outstanding at a time.
>
> For gRPC:
>
> - `SQLAllocHandle(ENV)` opens one channel to `transport.endpoint` and runs the
>   existing `hello` → `alloc_env` handshake on it. The channel plus the
>   server-side `alloc_env` scope is the environment's session. Connections
>   under that environment share the channel exactly as they share the pipe
>   today.
> - Channels are not pooled or shared across ODBC environments. Sharing would
>   cross the lifetime boundary (`free_env` must release exactly one session)
>   and would share credentials between DSNs that may use different UID/PWD.
> - `SQLDisconnect` leaves the session up (unchanged). `SQLFreeHandle(ENV)`
>   sends `free_env`, then closes the channel. There is no Job Object or child
>   to reap; closing the channel and dropping the client is the equivalent.
> - A dropped channel marks the environment transport dead. There is no
>   transparent reconnect; ODBC reconnect semantics stay as they are, and a new
>   environment is how an application re-establishes a session.
> - Per-environment serialization stays (ADR 0002 §1). HTTP/2 can multiplex, but
>   relaxing the one-data-request slot changes the in-flight and cancel model
>   and is a separate decision; it is out of scope here.
> - The server may serve many environments on one listener. Session identity is
>   the server-side `alloc_env` scope, not the listening port; the channel is
>   the client-side boundary.
> - `HelloRequest` / `HelloResponse` version negotiation and
>   `supports_cancel` carry over unchanged. The transport must not assume cancel
>   support because it happens to have cancellation primitives.

### ADR 0008 §5 (authentication failures and SQLSTATE mapping), verbatim

> TLS completes before the first `Request` (with mutual TLS when a client
> certificate is configured): the server certificate is validated and, when
> configured, the client certificate is presented during the handshake. A
> bearer token travels as metadata on every `Call`, including the first; the
> server validates it (and the client identity) **before dispatching** that
> call. No `hello` or `alloc_env` is processed on an unauthenticated channel.
> The handshake plus the first authenticated call are the establish phase for
> SQLSTATE purposes; no session exists until both succeed.
>
> - **Establish-time failures report `08001`.** This covers a TLS handshake
>   failure, an untrusted, expired, or hostname-mismatched server certificate, a
>   rejected client certificate, a required token that the server rejects on the
>   first authenticated call, and an unreachable endpoint. The environment is
>   allocated host-only without a session and records the failure for the
>   connect entrypoints, exactly as an unusable configuration does today;
>   `SQLAllocHandle(ENV)` itself still returns the handle.
> - **Mid-session failures report `08S01`.** A later `Call` rejected as
>   `UNAUTHENTICATED` or `PERMISSION_DENIED`, an expired or revoked token, a
>   certificate rejected after establishment, and a closed channel all mark the
>   session transport dead. Later calls fail fast with `08S01` and no reconnect
>   is attempted (ADR 0007 §3 and §5).
> - **Local configuration defects are `IM001`, not auth failures.** A missing
>   required key, an unreadable file, malformed PEM, a certificate/key mismatch,
>   an auth key under `pipe`, or an invalid endpoint is reported on the
>   host-only environment as a configuration error. It is not a `08001`.
> - Diagnostics name the key or source that failed and never the secret. An
>   authentication error from the peer is summarized by category; the
>   authorization header, token, key bytes, and file contents are never copied
>   into a diagnostic record.

### ADR 0008 §6 (abort grace period), verbatim

Note (2026-12-09, `7-grpc-abort-grace`): §6 is superseded. The backstop is
retired, not implemented; see `grpc-abort-grace.md`. The digest below is the
text this task captured.

> ADR 0007 §3 splits a per-request timeout from session death and allows a
> bounded grace before the transport tears the channel down. This ADR fixes the
> bound and the sequence:
>
> - On `ipc.timeout.ms` expiry, the gRPC transport cancels the in-flight RPC
>   (through its deadline or cancellation token). The runtime task ends; the
>   blocking adapter behind `recv` wakes when that completion is observed. The
>   timed-out request reports the transport-failure SQLSTATE for its phase —
>   `08001` establishing, `08S01` on an established connection (ADR 0002 §2).
> - The transport waits up to **5 seconds** (`ABORT_GRACE`) for `recv` to
>   return. If it returns within the grace, the session stays alive and later
>   requests proceed.
> - If `recv` has not returned after the grace, the transport closes the
>   channel and shuts down the runtime task, which unblocks `recv`
>   unconditionally, and marks the environment dead. Subsequent calls fail fast
>   with `08S01`; there is no reconnect.
> - **User-issued cancel backstop.** A user's `SQLCancel`/`SQLCancelHandle`
>   (ADR 0002 §4) whose target is still in flight is a second unary `Call` with
>   the same `ipc.timeout.ms` deadline. If it cannot be delivered or
>   acknowledged within that deadline plus `ABORT_GRACE`, the host follows
>   ADR 0002 §4's cancel-ack-timeout row: the original in-flight call and the
>   cancel call report `08001`, and the session is torn down. This does not
>   change the SQLSTATE of a request that timed out on its own: the transport's
>   internal post-timeout cancellation has no ODBC call of its own, and the
>   timed-out request keeps the phase-based `08001` or `08S01` from the first
>   bullet.
> - `ABORT_GRACE` is a fixed 5-second transport constant in v1, not a property
>   key. It is independent of `ipc.timeout.ms`; when `ipc.timeout.ms=0` disables
>   the deadline, the grace never starts. A deployment-tunable key can be added
>   later if operation shows a need.

Note (2026-12-09, `7-sqlcancel-statement`): the cancel-ack-timeout arm quoted
above is superseded by ADR 0002 §4 as amended. A missed cancel acknowledgement
reports `08001`; the gRPC transport abandons the in-flight calls and the session
stays usable, so it is not torn down. The rest of this section is unchanged.

### ADR 0002 §2 (per-request deadline), verbatim

> Add `ipc.timeout.ms` to `driver.properties`:
>
> - optional; default `30000`; `0` means no deadline;
> - validate it in `sdk/src/config.rs`; a non-numeric or negative value fails
>   `SQLAllocHandle(ENV)` with a clear message;
> - one deadline per request, not per sidecar;
> - applies to every cross-process request, including `free_env` and future
>   `free_stmt`.
>
> On expiry: record the transport-failure SQLSTATE on the calling handle, kill and
> reap the sidecar, mark the environment transport dead, and return `SQL_ERROR`.
> Later calls fail without blocking. `SQLFreeHandle(ENV)` remains idempotent and
> does not block on a dead child.
>
> The deadline covers the frame write as well as the response. A dedicated writer
> thread owns the pipe write half and receives encoded frames from an unbounded
> channel, so a sidecar that stops reading cannot block the caller in
> `write_frame`. On expiry the child is killed, which closes the pipe and
> unblocks the writer thread before `terminate` joins it.
>
> The SQLSTATE follows the phase, matching the host's existing transport rule:
> `08001` when the timed-out request was establishing the environment or a
> connection (`SQLAllocHandle(ENV)`, `SQLConnect`/`SQLDriverConnect`), and
> `08S01` when it interrupted an operation on an already-established connection
> (the reference's "communication link failure … before the function completed
> processing"). A timeout is a transport failure, not a special case: a hard pipe
> break and a missed deadline on the same operation report the same state. The
> diagnostic message names the deadline.

### ADR 0002 §4 (out-of-band cancellation), verbatim

> One data request plus at most one cancel control request may be outstanding.
> This adds no OS endpoint, no Windows handle inheritance, and no named-pipe ACL,
> and it reuses the existing framing and `request_id`.
>
> Protocol additions, negotiated by capability rather than a version bump:
>
> ```proto
> message HelloRequest {
>   uint32 min_version = 1;
>   uint32 max_version = 2;
>   bool supports_cancel = 3;      // host can send CancelRequest
> }
>
> message HelloResponse {
>   uint32 version = 1;
>   string implementation = 2;
>   bool supports_cancel = 3;      // sidecar can process CancelRequest
> }
>
> message CancelRequest {
>   uint64 target_request_id = 1;
> }
>
> message CancelResponse {
>   uint64 target_request_id = 1;
>   bool accepted = 2;
>   bool success = 3;
>   string sql_state = 4;
>   string error_message = 5;
> }
> ```
>
> `Request.body` gains `CancelRequest cancel = 30`; `Response.body` gains
> `CancelResponse cancel = 30`. Field 30 is outside the statement range 18–22.
>
> The host sends a cancel frame only when the sidecar advertised
> `supports_cancel`. A sidecar that does not advertise it never receives an
> unknown body and therefore never closes on it.
>
> Exports: `SQLCancel(SQLHSTMT)` and `SQLCancelHandle(SQLSMALLINT, SQLHANDLE)`.
> With the 52-entry export table at the time cancellation landed, these bring the
> total to 54.
>
> Semantics:
>
> | Situation | Original call | Cancel call |
> |---|---|---|
> | Cancelled | `SQL_ERROR`/`HY008` | `SQL_SUCCESS` |
> | Finished first | normal result | `SQL_SUCCESS` (advisory) |
> | Idle or wrong handle | unchanged | `SQL_SUCCESS`, no frame written |
> | Sidecar lacks support, operation in flight | unchanged until deadline | `SQL_ERROR`/`HYC00` |
> | Cancel ack timeout or transport failure | `08001` after kill | `SQL_ERROR`/`08001` |
> | Request timeout | `SQL_ERROR`/`08001` (establishing) or `08S01` (mid-operation) | n/a |
> | Valid `SQL_HANDLE_ENV` / `SQL_HANDLE_DESC` | n/a | `SQL_ERROR`/`HY092` |
> | Invalid handle of the named type | n/a | `SQL_INVALID_HANDLE` |
>
> The `HY092` row follows the
> [SQLCancelHandle reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlcancelhandle-function?view=sql-server-ver17):
> "*HandleType* was set to SQL\_HANDLE\_ENV or SQL\_HANDLE\_DESC" is `HY092`, and
> a handle that is not valid for the named type is `SQL_INVALID_HANDLE`.
>
> `SQLCancelHandle(DBC)` targets the in-flight request for that connection.
> `SQLCancelHandle(STMT)` targets a statement request, and `SQLCancel(stmt)`
> delegates to the statement form. Until cancellation is implemented, a statement
> cancel is a no-op success. The testable cancel path
> today is `SQLCancelHandle(SQL_HANDLE_DBC, ...)` during a hung connect or
> disconnect.
>
> The cancel ack uses the same per-request deadline (`ipc.timeout.ms`).

## Scenarios

- `grpc_lifecycle_and_free_env_close` - CSV server: alloc ENV, set ODBC version, connect, exec_direct a fixture query, fetch/getdata, disconnect, free ENV; `live_connections()` reaches 0 within 2 s.
- `grpc_query_tier_matches_the_captured_baselines` - the existing query runner against the grpc config passes every captured case.
- `grpc_function_replay_runs_against_the_server` - the existing function replay against the grpc config has 0 failed (the same pending set applies).
- `wrong_token_is_an_establish_failure_with_08001` - token server, wrong client token: alloc ENV `SQL_SUCCESS`, `SQLDriverConnect` `SQL_ERROR`/`08001`, no live channel, retry still `08001` quickly.
- `missing_credential_is_im001` - loopback grpc config with neither token nor mTLS: host-only ENV, connect entrypoint `SQL_ERROR`/`IM001`.
- `mutual_tls_requires_a_client_certificate` - server with a client CA: without a client certificate `SQLDriverConnect` `SQL_ERROR`/`08001`; with it, success.
- `malformed_reply_is_a_transport_failure_and_kills_the_session` - stub returns an echo-mismatched response to exec_direct: `SQL_ERROR`/`08S01`, session dead, next call fails fast with `08S01`, no panic.
- `oversize_reply_is_a_per_request_hy000_and_keeps_the_session` - stub returns a >64 MiB response: `SQL_ERROR`/`HY000`, session stays usable (the next `exec_direct` succeeds), process survives. Phase-10 Part 2 supersedes the phase-7 fatal-oversize rule.
- `per_request_timeout_keeps_the_session_alive` - `ipc.timeout.ms` ~200, stub delays the first exec_direct ~600 ms: that call is `SQL_ERROR`/`08S01`; after the handler returns a later exec_direct succeeds; `live_connections()` stays 1 (no channel teardown).
- `connection_cancel_reports_hy008_and_the_session_survives` - stub blocks `connect` until released; `SQLDriverConnect` on a thread; `SQLCancelHandle(DBC)` returns `SQL_SUCCESS`; the in-flight connect returns `SQL_ERROR`/`HY008`; a later call succeeds and the session stays live.
- `server_shutdown_is_08s01_and_never_reconnects` - after a live session, stop the server; exec_direct is `SQL_ERROR`/`08S01` within the bound and a second call fails fast with `08S01`.
- `grpc_cli_usage_requires_the_feature_and_rejects_pipe_flags` - default build: `--grpc` usage error/failure exit naming the `grpc` feature; feature build: `--grpc` rejects `--sidecar`, `--dm`, `--dsn`.
- `grpc_cli_lifecycle_and_query_waves_pass` - spawn the harness binary with `--library --grpc --queries` (and `--replay` when the suite stays fast) and assert exit 0.

## Expected outcomes

| Call | Return | SQLSTATE | Session / channel |
|---|---|---|---|
| `alloc_handle(ENV)` on a wrong token | `SQL_SUCCESS` | none | host-only, no session |
| `driver_connect` on a wrong token | `SQL_ERROR` | `08001` | no live channel; later retry is `08001` without I/O |
| `alloc_handle(ENV)` with no loopback credential | `SQL_SUCCESS` | none | host-only |
| `driver_connect` with no loopback credential | `SQL_ERROR` | `IM001` | no channel |
| `driver_connect`, mTLS server, no client cert | `SQL_ERROR` | `08001` | no channel |
| `driver_connect`, mTLS server, client cert | `SQL_SUCCESS` | none | channel live |
| `exec_direct`, echo-mismatched reply | `SQL_ERROR` | `08S01` | session dead; next call `08S01` |
| `exec_direct`, >64 MiB reply | `SQL_ERROR` | `08S01` | session dead; next call `08S01` |
| `exec_direct` #1, per-request delay | `SQL_ERROR` | `08S01` | session alive |
| `exec_direct` #2, after the handler returns | `SQL_SUCCESS` | none | `live_connections()` stays 1 |
| `driver_connect` on a thread, stub blocks | `SQL_ERROR` | `HY008` | session alive |
| `cancel_handle(DBC)` during that connect | `SQL_SUCCESS` | none | session alive |
| `driver_connect` after the cancel | `SQL_SUCCESS` | none | `live_connections()` stays 1 |
| `exec_direct` after server shutdown | `SQL_ERROR` | `08S01` | dead |
| `exec_direct` again | `SQL_ERROR` | `08S01` | fail fast, no reconnect |
| `free_handle(ENV)` on a live session | `SQL_SUCCESS` | none | channel closes; `live_connections()` 0 within 2 s |
| harness `--grpc` without the feature | process failure | n/a | stderr names the `grpc` feature |
| harness `--grpc --sidecar/--dm/--dsn` | process failure | n/a | stderr names the conflicting flag |
| harness `--library --grpc --queries` | process success | n/a | all cases pass |

## Harness contract (architect-settled, do not redesign)

### 1. Feature and dependencies

- Add an opt-in `grpc` feature to `flex-odbc-test-harness`. It enables
  `flex-odbc/grpc` and the optional dependencies `flex-odbc-server` (with its
  `grpc` feature), `flex-odbc-rust-sample`, `tokio` (`macros`,
  `rt-multi-thread`, `time`, `sync`, `net`), and `rcgen`. Keep `tempfile` (it is
  already a regular dependency).
- The default build and every existing pipe tier stay unchanged and
  tonic-free. A default build must compile no tonic, rustls, or rcgen.
- The sample's `controller` module is private today. Add the minimal
  `pub use controller::RequestRouter;` (or make the module `pub`) so the harness
  can route through the unchanged router. Do not extract or restructure
  `RequestRouter` or `CsvBackend`, and do not change the pipe bytes.

### 2. `test-harness/src/grpc_conformance.rs` (feature-gated helpers)

Gate the module behind `#[cfg(feature = "grpc")]` and expose it as
`pub mod grpc_conformance;` so `tests/grpc_conformance.rs` can use it. It owns:

- **PKI.** `rcgen` mints a self-signed server leaf with SANs `localhost` and
  `127.0.0.1`, and an optional client leaf, following
  `crates/flex-odbc-server/src/test_support.rs` (which is test-private and not
  reusable). No private keys are checked in.
- **`GrpcConfig` guard.** A temp directory holding `driver.properties`, the PEM
  files, and the token file, with an `EnvGuard` that sets `FLEX_ODBC_CONFIG`
  and `FLEX_ODBC_SAMPLE_DATA` and restores both on drop. The property file
  contains `protocol.type=protobuf`, `transport.type=grpc`,
  `transport.endpoint=https://127.0.0.1:<port>`, `transport.tls.ca=<path>`,
  `transport.tls.server_name=localhost`, `transport.token.file=<path>` when a
  token is used, `transport.tls.cert`/`transport.tls.key` when mTLS is used,
  and optional `ipc.timeout.ms`. Paths are absolute or resolve against the
  config directory (ADR 0008 §4).
- **`BoundServer` harness.** Bind an in-process TLS server on `127.0.0.1:0` with
  a `SessionFactory` and serve it on a scoped thread with a shutdown signal.
  Expose `local_addr()`, `live_connections()`, and a stop that joins the serve
  thread. Two handler kinds:
  - a CSV session that loads `CsvBackend` per channel and routes through
    `RequestRouter`, returning `SessionReply { response, close }` and calling
    `backend.free_env()` on close (mirror the sample's `CsvSession`);
  - a test-only stub with canned `hello`, `alloc_env`, `alloc_connect`,
    `connect`, `exec_direct`, `disconnect`, `free_connect`, and `free_env`
    replies that echo the request id. Modes: delay a named call, block a named
    call until released (signal completion), return a mismatched request id,
    return a wrong body, and return a response whose encoded size exceeds
    `MAX_MESSAGE_SIZE` (64 MiB).
- **Lifecycle runner.** Run the existing `run_ok_path` lifecycle body against
  the CSV server with `Expectations { report: false, pidfile: false }` and the
  grpc config guard, not a `SidecarConfig` and not a spawned sidecar. Factor the
  config dependency (a config trait, an optional config, or a grpc-specific
  runner) so the pipe call site is unchanged. The in-process server reads
  fixture data via `FLEX_ODBC_SAMPLE_DATA`, which the guard sets before the
  server starts.

### 3. Harness CLI (`test-harness/src/main.rs`)

- Add `--grpc`, valid only together with `--library` or `--dll`. It starts a
  CSV-mode in-process server, installs the `GrpcConfig`, and runs the lifecycle
  suite. With `--replay` / `--queries`, it bypasses the `--sidecar` command
  loop and calls the existing `function_baseline_replay::replay_document` /
  `query_baseline_replay::run_query_cases` once with the driver under the grpc
  config, printing the existing summaries and returning failure if any case
  fails.
- Reject `--grpc` with `--sidecar`, `--dm`, or `--dsn`, and `--grpc` without a
  driver mode, with a usage error and failure exit; the message names the
  conflicting flag.
- Without the `grpc` feature, `--grpc` is a usage error and failure exit whose
  message names the `grpc` feature. Do not silently fall back to pipe.
- Update the usage text with `--grpc`, its valid combinations, and the feature
  requirement.
- Split `grpc_cli_usage_requires_the_feature_and_rejects_pipe_flags` across the
  two builds, with one function per half under that scenario name. The
  default-build half lives in a new ungated `test-harness/tests/cli_usage.rs`
  and invokes `CARGO_BIN_EXE_flex-odbc-test-harness` with `--grpc`, asserting a
  failure exit whose stderr names the `grpc` feature. The feature-on half lives
  in `test-harness/tests/grpc_conformance.rs` and asserts the `--sidecar`,
  `--dm`, `--dsn`, and missing-driver-mode rejections.

### 4. `DriverApi` wrappers (test-harness only)

- Add `fn cancel_handle(&self, handle_type: SQLSMALLINT, handle: SQLHANDLE) ->
  SQLRETURN` to `DriverApi` and `cancel_handle(...)` free functions.
  `LibraryDriver` calls the re-exported `SQLCancelHandle`; `DllDriver` loads
  and stores an `SQLCancelHandle` symbol (`unsafe extern "system" fn(SQLSMALLINT,
  SQLHANDLE) -> SQLRETURN`). No other export surface changes.
- Expose the in-process server's `live_connections()` to the tests through the
  `grpc_conformance` harness. The existing `DriverApi` methods cover the rest
  (`alloc_handle`, `set_env_attr`, `driver_connect`, `exec_direct`,
  `fetch`, `get_data_bytes`, `disconnect`, `free_handle`, `diagnostics`).

## Required host change (architect-approved, in scope)

The conformance goal is a per-request timeout that loses the request, not the
session. On gRPC, an `ipc.timeout.ms` expiry aborts only the in-flight RPC and
keeps the channel and session usable (ADR 0007 §3). Pipe behavior is unchanged:
a pipe deadline still kills and reaps the sidecar and the session is dead
(ADR 0002 §2).

The frozen minimal rule: in the mid-operation transport-error arms, on
`IpcError::Timeout` or `IpcError::Aborted` do not call `env.shutdown()`; the
transport has already applied its fate (pipe: killed and reaped, session dead;
gRPC: RPC aborted, session alive). Every other `Err` keeps the existing
`env.shutdown()`. The coder chooses the minimal mechanism to express this (for
example a `session_aborted` predicate on `IpcError`); the contract, not the
mechanism, is frozen. Keep every existing pipe test green.

Affected call sites verified (the unconditional `env.shutdown()` on the
transport-error arm):

- `sdk/src/odbc/ffi/statement.rs`: `exec_direct` at 140-145, and the same pattern
  in `prepare` 308-315, `execute` 619-626, `describe_param` 948-955, `fetch`
  1186-1193, and the catalog/data arms at 2153-2160, 2354-2361, 2591-2598,
  2813-2820, 3044-3051, 3262-3269, 3469-3476, 3701-3711, and 3923-3930.
- `sdk/src/odbc/ffi/allocation.rs`: `alloc_connect` at 102-115.
- `sdk/src/odbc/ffi/connection.rs`: `get_info` transport arm at 527-533,
  `disconnect` at 687-698, `connect_forwarded` at 865-878, and the
  Windows test-connect helper at 1264-1274.
- `sdk/src/odbc/ffi/env.rs`: `set_env_attr` at 304-317.

These stay as they are: establishment failures (`08001` phase) still
shut down and leave a host-only environment; fatal transport errors
(`IpcError::Closed`, `Protocol`, `Unauthenticated`) still shut down; the cancel
acknowledgement failure still reports `08001` and tears down (ADR 0002 §4); and
the intentional `free_env` / test-cleanup shutdowns remain
(`allocation.rs:194-195`, `connection.rs:1332-1333`).

Required SDK tests (feature-gated) plus the end-to-end scenario:

- `established_timeout_keeps_the_session_alive` - an established call misses
  `ipc.timeout.ms`: the call reports `SQL_ERROR`/`08S01`, the session is not
  dead, a later call succeeds, and the channel stays open.
- `abort_cancels_the_in_flight_call_and_unblocks_recv` - keep the existing
  transport test green: the abort sentinel unblocks `recv` deterministically and
  the session stays alive.
- Pipe fate is unchanged: keep the existing pipe deadline tests green (for
  example `pipe_request_deadline_still_kills_the_session` in
  `sdk/src/sidecar.rs`); this task does not change pipe fate.
- `per_request_timeout_keeps_the_session_alive` - the end-to-end scenario in the
  matrix below, with `live_connections()` staying 1.

## Required test matrix

All waits are bounded at 2 s unless the scenario states otherwise. Every network
test uses a real loopback listener and the generated in-process server. Config
tests run under `--test-threads=1` because the `GrpcConfig` guard mutates
process-global environment variables.

| Test | Contract |
|---|---|
| `grpc_lifecycle_and_free_env_close` | CSV server: `alloc_handle(ENV)`, `set_env_attr(ODBC_VERSION)`, `driver_connect`, `exec_direct` a fixture query, `fetch` + `get_data_bytes`, `disconnect`, `free_handle(ENV)`; every call succeeds and `live_connections()` reaches 0 within 2 s. `free_env` is the close. |
| `grpc_query_tier_matches_the_captured_baselines` | Under a CSV-mode `GrpcConfig`, `query_baseline_replay::run_query_cases` reports every `query_cases()` outcome `Ok`. The same JSON oracle; no case is skipped. |
| `grpc_function_replay_runs_against_the_server` | Under the same config, `function_baseline_replay::replay_document` reports `failed.is_empty()`; the pending set is the checked-in set (no new pending entries). |
| `wrong_token_is_an_establish_failure_with_08001` | Server token `A`, client `transport.token.file` = `B`. `alloc_handle(ENV)` `SQL_SUCCESS`; `driver_connect` `SQL_ERROR`/`08001` on the DBC; `live_connections()` reaches 0; a second `driver_connect` is `SQL_ERROR`/`08001` and writes no new channel. |
| `missing_credential_is_im001` | Loopback endpoint, no token file, no mTLS. `alloc_handle(ENV)` `SQL_SUCCESS`; `driver_connect` `SQL_ERROR`/`IM001` (the stored local configuration defect); no channel. |
| `mutual_tls_requires_a_client_certificate` | Server `client_ca_pem` = the minted client leaf. Client without cert/key: `driver_connect` `SQL_ERROR`/`08001`. Client with the minted cert/key and the server CA trusted: `driver_connect` `SQL_SUCCESS`; the session is live. |
| `malformed_reply_is_a_transport_failure_and_kills_the_session` | Stub echoes a different `request_id` for `exec_direct`. `exec_direct` `SQL_ERROR`/`08S01` (the host's `IpcError::Protocol` is fatal); the next `exec_direct` is `SQL_ERROR`/`08S01` promptly; the process does not panic. |
| `oversize_reply_is_a_per_request_hy000_and_keeps_the_session` | Stub returns an `OperationResponse` whose encoded size exceeds 64 MiB. The generated server's encoding bound rejects it; `exec_direct` is `SQL_ERROR`/`HY000` (phase-10 Part 2: an over-limit decode is a non-fatal per-request failure); the next call is `SQL_SUCCESS` (session usable); the process survives. |
| `per_request_timeout_keeps_the_session_alive` | Requires the Required host change above. `ipc.timeout.ms=200`; the stub delays the first `exec_direct` by ~600 ms. The first call is `SQL_ERROR`/`08S01`. Wait (bounded) for the stub's completion signal, then a second `exec_direct` is `SQL_SUCCESS`; `live_connections()` stays 1 throughout (no channel teardown). |
| `connection_cancel_reports_hy008_and_the_session_survives` | Stub blocks `connect` until released. `driver_connect` on a thread; `cancel_handle(SQL_HANDLE_DBC, dbc)` is `SQL_SUCCESS`; the in-flight `driver_connect` returns `SQL_ERROR`/`HY008`; release the handler, retry `driver_connect` `SQL_SUCCESS`; `live_connections()` stays 1. |
| `server_shutdown_is_08s01_and_never_reconnects` | Establish a live session, then stop the serve thread. `exec_direct` is `SQL_ERROR`/`08S01` within 2 s; a second `exec_direct` is `SQL_ERROR`/`08S01` promptly and no new channel appears. |
| `grpc_cli_usage_requires_the_feature_and_rejects_pipe_flags` | Default build (no feature): `flex-odbc-test-harness --grpc` exits failure and stderr names the `grpc` feature. Feature build: `--grpc` with `--sidecar`, `--dm`, or `--dsn` (and `--grpc` without `--library`/`--dll`) exits failure and names the conflict. |
| `grpc_cli_lifecycle_and_query_waves_pass` | Spawn `CARGO_BIN_EXE_flex-odbc-test-harness` with `--library --grpc --queries`; assert exit 0. Add `--replay` to the same invocation only if the run stays within the CI bound; if included, assert exit 0 with it. |

Malformed clarification (settled): the `08S01` scenario asserts only the
echo-mismatched reply (`IpcError::Protocol`, session dead). A well-formed reply
with a matching request id but an unexpected body is `HY000` and keeps the
session (`sdk/src/odbc/ffi/statement.rs:132-139`; pipe precedent in
`test-harness/tests/transport_failures.rs:87-109`). It is documented here but is
not a contractual scenario.

## Replay plan

- `DriverApi` methods needed: `cancel_handle` (new), plus the existing
  `alloc_handle`, `set_env_attr`, `driver_connect`, `exec_direct`, `fetch`,
  `get_data_bytes`, `disconnect`, `free_handle`, and `diagnostics`. The
  `grpc_conformance` helpers supply the config, server, and
  `live_connections()`.
- Replay test location and scenario filter: `test-harness/tests/grpc_conformance.rs`
  (`cargo test -p flex-odbc-test-harness --features grpc --test grpc_conformance
  -- --test-threads=1`). There is no baseline scenario filter; the query and
  function tiers use the full checked-in documents.
- `PENDING_REPLAY` entries this spec adds or removes: none. No scenario is
  added to `REQUIRED_SCENARIOS`, and no `PENDING_REPLAY` entry changes.
- Assertions: direct return-code and SQLSTATE assertions on the handle
  (`diagnostics()`), plus `live_connections()` and process exit codes. There is
  no `step_matches` / captured-field matching in this task.

## Commands / gate

Default gate unchanged:

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
.\scripts\test.ps1
```

Feature commands:

```powershell
cargo test -p flex-odbc --features grpc --lib -- --test-threads=1
cargo clippy -p flex-odbc --features grpc --all-targets -- -D warnings
cargo test -p flex-odbc-test-harness --features grpc --test grpc_conformance -- --test-threads=1
cargo clippy -p flex-odbc-test-harness --features grpc --all-targets -- -D warnings
cargo build --release -p flex-odbc --features grpc
cargo build -p flex-odbc-test-harness --features grpc
target\debug\flex-odbc-test-harness.exe --dll target\release\flex_odbc.dll --grpc --queries
```

CI: add a new `grpc-conformance` job (the existing `build-test` job is
unchanged) on `windows-latest` with checkout, the pinned Rust 1.100.1 toolchain
(rustfmt + clippy), the Cargo cache, and these steps:

1. `cargo fmt --all -- --check`
2. `cargo clippy -p flex-odbc --features grpc --all-targets -- -D warnings`
3. `cargo test -p flex-odbc --features grpc --lib -- --test-threads=1`
4. `cargo clippy -p flex-odbc-test-harness --features grpc --all-targets -- -D warnings`
5. `cargo test -p flex-odbc-test-harness --features grpc --test grpc_conformance -- --test-threads=1`
6. `cargo build --release -p flex-odbc --features grpc`
7. `cargo build -p flex-odbc-test-harness --features grpc`
8. `target\debug\flex-odbc-test-harness.exe --dll target\release\flex_odbc.dll --grpc --queries`

The coder updates `BUILD.md` (feature commands), `DEVELOPMENT.md` (the new
tier and its test file), ADR 0007/0008 implementation status (end-to-end
conformance landed; C#/Java SDKs and deployment still queued), the gRPC bullet
in `docs/archive/deferred.md` (the end-to-end path and CI job now exist; list what
remains), and the pipe-only claim in `sdk/src/ipc/mod.rs` if it no longer
describes the code.

## Out of scope / recorded

- No `proto/*.proto` or `PROTOCOL_VERSION` change; no second envelope.
- No C# or Java server SDK; no deployment; loopback only (no remote endpoint
  provisioning).
- No mid-session auth revocation: it is covered by the `grpc-client-auth` unit
  tests; the server SDK cannot revoke a token after establishment.
- Statement `SQLCancel` is an advisory no-op, so the end-to-end cancel case is
  connection-scoped (`SQLCancelHandle(SQL_HANDLE_DBC, ...)` during a hung
  connect). Superseded 2026-12-09 by `7-sqlcancel-statement`: a matching
  statement cancel now sends `CancelRequest` and the original reports `HY008`
  (see `sqlcancel-statement.md`).
- "Malformed" is a valid gRPC response the host rejects (echo/body), not
  corrupt wire bytes. "Oversize" is rejected by the server's 64 MiB encoding
  bound before the host allocates it.
- The ADR 0008 §6 five-second `ABORT_GRACE` backstop teardown is not
  implemented in v1. `GrpcAbort::abort` cancels the in-flight tokens and pushes
  an `IpcError::Aborted` sentinel, so the blocking `recv` returns
  deterministically; the defensive watchdog has no deterministic trigger.
  Superseded 2026-12-09 by `7-grpc-abort-grace`: §6 retires the backstop
  instead of implementing it (see `grpc-abort-grace.md`).

## Conflicts / pending

None open. The four earlier questions are settled by the architect:

- Per-request timeout with session survival is approved and in scope; see
  Required host change above.
- Malformed is the echo-mismatch case (`08S01`, session dead); the wrong-body
  `HY000` case is documented but is not a contractual scenario.
- The sample router re-export is approved as the minimal `pub use` only, with
  no restructuring.
- The CLI usage assertion is split into an ungated `cli_usage.rs` half and a
  feature-gated half, each with its own function under the scenario name.

## Mutual-TLS cross-language matrix (7-grpc-mtls-conformance)

Task: `7-grpc-mtls-conformance`. Branch: `feat/grpc-mtls-conformance`. This
section is the frozen contract for that task; the sections above are the landed
`7-grpc-conformance` contract and stay unchanged.

There is no ODBC entrypoint and no SQL Server capture. The oracle is the
cross-language tests below. No `function-baselines.json` /
`query-baselines.json` change, no `REQUIRED_SCENARIOS` change, no export-table
change, no `proto/*.proto` or `PROTOCOL_VERSION` change, and no change to the
pipe frame bytes.

### Normative sources

- ADR 0008 §5 (reproduced above): a configured client certificate is presented
  during the TLS handshake, which completes before the first `Request`; a
  rejected client certificate is an establish-time failure and, on the host,
  reports `08001` with no session and no `hello`/`alloc_env` dispatched.
- ADR 0007 §5 (reproduced above): one environment is one channel; a failed
  handshake creates no session and leaves nothing to reap.
- `docs/archive/deferred.md` (Phase 7 gRPC bullet): the C# and Java SDK runs prove the
  minimal handshake/token/cancel/cleanup/bounds path but do not exercise the
  mTLS handshake or a rejected client certificate.

Mutual TLS here means the server is configured with a client CA and no bearer
token, so it requires a client certificate for the handshake. The matrix is the
same three observable cases in each language's conformance run:

| Case | Server | Client | Observable |
|---|---|---|---|
| no certificate | client CA configured | no client certificate | handshake rejected; no session created; no request dispatched |
| untrusted certificate | trusts client identity A | presents client identity B | handshake rejected; no session created; no request dispatched |
| trusted certificate | trusts client identity A | presents client identity A | handshake succeeds; each language's session path succeeds; exactly one session created and closed |

In the Rust host run the two rejected cases are `SQLDriverConnect`
`SQL_ERROR`/`08001` with `live_connections() == 0` and a second connect that is
`08001` within `WAIT` without a new channel; the accepted case is
`SQL_SUCCESS` with `live_connections() == 1`. In C# and Java there is no ODBC
SQLSTATE: the rejected cases assert the gRPC call fails (`RpcException` /
`StatusRuntimeException`) within a 2 s deadline and the session factory created
zero sessions; the accepted case asserts the `hello`, `alloc_env`, and
`free_env` replies and one created session. A TLS stack may surface the
handshake rejection as any gRPC status; the contract is the rejection plus the
zero-session count, not a specific status code.

### Rust harness

`test-harness/tests/grpc_conformance.rs`:

- Keep and extend `mutual_tls_requires_a_client_certificate`: server
  `start_csv_server(&pki, None, Some(&pki.client_cert))`; a client configured
  with a token but no client certificate is `SQL_ERROR`/`08001`,
  `live_connections() == 0`, and a retry is `08001` within `WAIT`; a client
  configured with `&pki.client_cert`/`&pki.client_key` connects `SQL_SUCCESS`,
  `live_connections() == 1`, and frees to zero.
- Add `mutual_tls_rejects_an_untrusted_client_certificate`: mint a second
  `Pki` (`untrusted`); the server trusts only the first `pki.client_cert`; a
  client presenting `untrusted.client_cert`/`key` is `SQL_ERROR`/`08001`,
  `live_connections() == 0`, and a retry is `08001` within `WAIT`.
- No change to `test-harness/src/grpc_conformance.rs` is required: a second
  `Pki::generate()` supplies the untrusted identity, and `GrpcConfig` already
  writes `TransportTlsCert`/`TransportTlsKey`. A minimal helper change is
  allowed only if the test cannot express the case otherwise.

### C# server SDK

`samples/csharp-sample/test/Server/GrpcTestSupport.cs`:

- Extend `Connect(bound, pki, bool withClientCertificate = false,
  X509Certificate2? clientCertificate = null)`: when `clientCertificate` is
  non-null, present it; otherwise present `pki.ClientCertificate` when
  `withClientCertificate` is true. Existing call sites stay valid.
- `TestPki` already mints a CA, a server leaf, and a client leaf; a second
  `TestPki.Generate()` supplies the untrusted client identity.
- Add a 2 s deadline to the rejection calls in the test (for example a
  `Call(..., TimeSpan deadline)` overload) so a failed handshake cannot hang.

`samples/csharp-sample/test/Server/GrpcServerTests.cs`:

- Add `MutualTlsRequiresATrustedClientCertificate`:
  - Server `Config(pki, token: null, mutualTls: true)` (client CA = the CA,
    no bearer token).
  - `Connect(bound, pki)` with no client certificate: the first `Call` throws
    `RpcException`; the factory created zero sessions.
  - `Connect(bound, pki, clientCertificate: pki.ClientCertificate)`: `Hello`
    succeeds, `AllocEnv`/`FreeEnv` succeed, and the factory created and closed
    one session.
  - `Connect(bound, pki, clientCertificate: untrusted.ClientCertificate)`: the
    first `Call` throws `RpcException`; the session counts do not change.

### Java server SDK

`samples/java-sample/src/test/java/dev/flexconnect/odbc/server/GrpcTestSupport.java`:

- Add `config(TestPki pki, String token, byte[] clientCaPem)` and keep the
  existing `config(pki, token)` delegating with `null`.
- Add `channel(bound, pki, TestPki client)` that adds
  `SslContextBuilder.forClient().keyManager(client.certFile, client.keyFile)`;
  keep `channel(bound, pki)` delegating with `null`.
- A second `TestPki` is the trusted client identity (the server's client CA is
  that certificate); a third `TestPki` is the untrusted identity. If Netty
  rejects a self-signed leaf as a client identity or trust anchor, mint a test
  CA with the existing BouncyCastle test dependency and sign the server and
  client leaves; the three observable cases above, not the PKI shape, are the
  contract.
- The channel already applies `withDeadlineAfter(2, SECONDS)`; keep it.

`samples/java-sample/src/test/java/dev/flexconnect/odbc/server/GrpcServerTest.java`:

- Add `mutualTlsRequiresATrustedClientCertificate` with the same three cases:
  no client certificate and an untrusted certificate each throw
  `StatusRuntimeException` with zero created sessions; the trusted certificate
  completes `hello`, `alloc_env`, and `free_env` with one created session.

### CI leg

Add a `grpc-mtls-conformance` job to `.github/workflows/ci.yml` (independent,
like `grpc-conformance`; the existing jobs stay unchanged):

1. checkout; install the pinned Rust 1.100.1 toolchain; cache Cargo;
2. `cargo test -p flex-odbc-test-harness --features grpc --test grpc_conformance mutual_tls -- --test-threads=1`;
3. install .NET 10; `dotnet test samples/csharp-sample/test/Sidecar.Tests.csproj --nologo --filter "FullyQualifiedName~MutualTls"`;
4. install JDK 21 and Maven with the Maven cache; `mvn -B -f samples/java-sample/pom.xml -Dtest=GrpcServerTest#mutualTlsRequiresATrustedClientCertificate test`.

The Rust filter selects both mutual-TLS tests, the C# filter selects the new
test method, and the Java `-Dtest` selects the new method.

### Docs

`docs/archive/deferred.md` (Phase 7 gRPC bullet): after the tests land, state that the
cross-language matrix now exercises the mTLS handshake and the two rejected
certificate cases, and list what remains: the C#/Java runs still cover only the
server-SDK surface (handshake/session/auth/cancel/cleanup/bounds), not the host
query/function-replay tiers; there is no host-to-C#/Java cross-implementation
gRPC run; there is no intermediate-chain loading in C#; deployment automation
stays open. The ADR 0008 §6 `ABORT_GRACE` backstop was later retired by
`7-grpc-abort-grace` rather than implemented.

### Gate

Default gate unchanged (`fmt`, `clippy --workspace --all-targets -D warnings`,
`.\scripts\test.ps1`). Feature checks for this task:

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test -p flex-odbc-test-harness --features grpc --test grpc_conformance mutual_tls -- --test-threads=1
dotnet test samples/csharp-sample/test/Sidecar.Tests.csproj --nologo --filter "FullyQualifiedName~MutualTls"
mvn -B -f samples/java-sample/pom.xml -Dtest=GrpcServerTest#mutualTlsRequiresATrustedClientCertificate test
.\scripts\test.ps1
```

The C# and Java suites require their toolchains (.NET 10, JDK 21, Maven). If a
toolchain is unavailable, the coder reports the skipped command; the CI leg is
the backstop. Do not weaken or skip a test to make a local run pass.

## Server-reported per-request failures (`arch-f3-server-panic`)

This section is the frozen cross-tier contract for this task; the landed
sections above stay unchanged. The contract itself is in
`grpc-transport-client.md` ("Server-reported per-request failures"). There is
no ODBC entrypoint and no SQL Server capture, so `task-tester` contributes no
baseline change; the oracle is the harness case below plus the host transport
test in `sdk/src/ipc/grpc.rs`.

- Stub fault: add a `panic` action for a named `StubCall` to
  `test-harness/src/grpc_conformance.rs`. The stub handler panics on that call;
  the real `flex-odbc-server` session catches it and answers the pinned
  `Status::internal("sidecar handler panicked")`. This is the cross-implementation
  point: the host sees exactly what a panicking production handler produces.
- Scenario `handler_panic_is_a_per_request_hy000_and_keeps_the_session` in
  `test-harness/tests/grpc_conformance.rs`: panic the first `exec_direct`.
  That call is `SQL_ERROR`/`HY000` on the statement (not `08S01`); a second
  `exec_direct` succeeds; `live_connections()` stays 1 (no channel teardown).
- The existing `malformed_reply_is_a_transport_failure_and_kills_the_session`
  stays as it is: an in-band echo mismatch is still fatal `Protocol` ->
  `08S01` with a dead session. Only the pinned handler-containment status and
  `FailedPrecondition` become the non-fatal `HY000` case.
- Phase-10 Part 2 (`docs/test-specs/phase-10/wire-evolution.md`) supersedes the
  phase-7 fatal-oversize rule: an over-limit reply decode is now a per-request
  `SQL_ERROR`/`HY000` and the session stays usable, proven by
  `oversize_reply_is_a_per_request_hy000_and_keeps_the_session`. A malformed
  reply other than the size limit (the echo mismatch above) stays fatal
  `08S01`.

| Call | Return | SQLSTATE | Session / channel |
|---|---|---|---|
| `exec_direct` #1, handler panics | `SQL_ERROR` | `HY000` | session alive |
| `exec_direct` #2, after the panic | `SQL_SUCCESS` | none | `live_connections()` stays 1 |

Gate: default gate unchanged; run the conformance tier with
`cargo test -p flex-odbc-test-harness --test grpc_conformance -- --test-threads=1`
(the `grpc` feature has been removed; the suite is unconditional) and the SDK
tests with `cargo test -p flex-odbc --lib -- --test-threads=1`.

## Cross-language host tiers (7-grpc-csharp-java-host-tiers)

Task: `7-grpc-csharp-java-host-tiers`. Branch:
`feat/grpc-cross-language-host-tiers`. The frozen contract is
`docs/test-specs/phase-7/grpc-cross-language-host-tiers.md`; the sections above
are the landed Rust-side contract and stay unchanged.

There is no ODBC entrypoint and no SQL Server capture; `task-tester` is not
applicable. The oracles are the same checked-in `function-baselines.json` and
`query-baselines.json` documents and the harness exit code.

Landed: `test-harness/src/grpc_conformance.rs::run_cli_sidecars` starts each
`--sidecar` command once as a gRPC server through `GrpcCommandServer`, which
appends the minted TLS/token flags and waits for the child's
`grpc listening on <addr>` line. One invocation then runs the lifecycle body
(`PASS  <command>`) and, with `--replay` or `--queries`, the same golden replays
the in-process Rust tier uses. `scripts/test.ps1` runs the release-DLL base
lifecycle for the Rust, C#, and Java commands and the library
`--replay --queries` waves for C# and Java; the reduced Rust starter (ADR
0015) runs the base lifecycle plus `--queries --case customer_types --case longvarchar_20kb`. The
`rust-sample`, `csharp-sample`, and `java-sample` CI jobs run the base
lifecycle plus the sample's golden wave in DLL
mode against each sample's server. Verified against origin/main binaries on
2026-12-09: C# and Java each print `PASS  <command>`, replay
`627 passed, 55 pending, 0 failed`, and queries `3 passed, 0 failed`. Counts
track the checked-in documents; the assertion is `0 failed` and no new pending
entry.

This supersedes the earlier "No C# or Java server SDK" out-of-scope item above:
the server SDKs landed in `7-grpc-server-sdks-csharp-java`, the mutual-TLS cases
in `7-grpc-mtls-conformance`, and the host lifecycle/replay/query tiers in this
task.

Remaining matrix gaps: deployment automation (remote endpoint provisioning,
certificate and token distribution, rotation), authorization policy, and C#
intermediate-chain loading. The mTLS host tier is not driven from the Rust
harness; the three mutual-TLS cases stay in the server-SDK suites and the
`grpc-mtls-conformance` job.
